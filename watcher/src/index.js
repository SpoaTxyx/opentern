// OpenDesk Terminal external watcher.
//
// Personal, single-user Cloudflare Worker: OpenDesk syncs only the
// minimal rule for each mobile alert that a public source can watch
// while the computer is off. No portfolio, balances, addresses, API
// keys or position size ever reach this Worker. The shared secret and
// the ntfy topic are the only credentials here; both are made on the
// user's computer and kept in its keychain there.
//
// Free-plan shape (checked against Cloudflare's official limits on
// 2026-12-22): one cron invocation a minute is 1,440 a day of the
// 100,000 free requests; D1 (5M rows read / 100k written a day free)
// holds state because KV's 1,000 free writes a day cannot take a
// heartbeat plus rule state every minute. CPU is capped at 10 ms per
// invocation on the free plan, so this file stays dependency-free,
// fetches are grouped by source, and slow series are checked at most
// every half hour. Waiting on fetch/D1 does not count as CPU time.

export const VERSION = 1;
export const PC_ALIVE_MS = 180_000;
export const SERIES_EVERY_MS = 30 * 60_000;
const MAX_RULES = 100;
const MAX_BODY_BYTES = 256 * 1024;
const MAX_FETCHES = 40;

const OPS = new Set(["crossing", "crossing_up", "crossing_down", "greater", "less"]);
const FREQS = new Set(["once", "once_per_bar", "once_per_bar_close", "every_time"]);
const PRIORITIES = new Set(["low", "normal", "high", "urgent"]);
const KINDS = new Set(["price", "move", "series", "new_value", "stale", "event"]);
// A scheduled-event notice may still go out this long after its due
// time (the watcher or ntfy was down); later than that it is stale
// news and the occurrence is skipped.
export const EVENT_GRACE_MS = 12 * 3_600_000;

// Public series this watcher can read without the user's keys. FRED
// series and BGeometrics need the user's own key and stay
// computer-only (scheduled FRED events arrive as synced dates);
// DeFiLlama's whole-history replies are too large for the free CPU
// budget, so those series stay computer-only too.
export const SERIES_SOURCES = {
  "ECB:DFR": { type: "csv", url: "https://data-api.ecb.europa.eu/service/data/FM/B.U2.EUR.4F.KR.DFR.LEV?format=csvdata&detail=dataonly&lastNObservations=2" },
  "ECB:MRO": { type: "csv", url: "https://data-api.ecb.europa.eu/service/data/FM/B.U2.EUR.4F.KR.MRR_FR.LEV?format=csvdata&detail=dataonly&lastNObservations=2" },
  "ECB:ESTR": { type: "csv", url: "https://data-api.ecb.europa.eu/service/data/EST/B.EU000A2X2A25.WT?format=csvdata&detail=dataonly&lastNObservations=2" },
  "ECB:EURUSD": { type: "csv", url: "https://data-api.ecb.europa.eu/service/data/EXR/D.USD.EUR.SP00.A?format=csvdata&detail=dataonly&lastNObservations=2" },
  "ECB:AAA2Y": { type: "csv", url: "https://data-api.ecb.europa.eu/service/data/YC/B.U2.EUR.4F.G_N_A.SV_C_YM.SR_2Y?format=csvdata&detail=dataonly&lastNObservations=2" },
  "ECB:AAA10Y": { type: "csv", url: "https://data-api.ecb.europa.eu/service/data/YC/B.U2.EUR.4F.G_N_A.SV_C_YM.SR_10Y?format=csvdata&detail=dataonly&lastNObservations=2" },
  "ECB:AAA30Y": { type: "csv", url: "https://data-api.ecb.europa.eu/service/data/YC/B.U2.EUR.4F.G_N_A.SV_C_YM.SR_30Y?format=csvdata&detail=dataonly&lastNObservations=2" },
  "ESTAT:HICP_EA": { type: "csv", url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/prc_hicp_minr/M.RCH_A.TOTAL.EA?format=SDMX-CSV&lastNObservations=2" },
  "ESTAT:HICP_ES": { type: "csv", url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/prc_hicp_minr/M.RCH_A.TOTAL.ES?format=SDMX-CSV&lastNObservations=2" },
  "ESTAT:GDP_EA": { type: "csv", url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/namq_10_gdp/Q.CLV_PCH_PRE.SCA.B1GQ.EA?format=SDMX-CSV&lastNObservations=2" },
  "ESTAT:GDP_ES": { type: "csv", url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/namq_10_gdp/Q.CLV_PCH_PRE.SCA.B1GQ.ES?format=SDMX-CSV&lastNObservations=2" },
  "ESTAT:UNEMP_EA": { type: "csv", url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/une_rt_m/M.SA.TOTAL.PC_ACT.T.EA21?format=SDMX-CSV&lastNObservations=2" },
  "ESTAT:UNEMP_ES": { type: "csv", url: "https://ec.europa.eu/eurostat/api/dissemination/sdmx/2.1/data/une_rt_m/M.SA.TOTAL.PC_ACT.T.ES?format=SDMX-CSV&lastNObservations=2" },
};

const CM_METRICS = {
  BTC: ["PriceUSD", "CapMVRVCur", "AdrActCnt", "TxCnt", "HashRate", "FlowInExNtv", "FlowOutExNtv", "SplyExNtv", "CapMrktCurUSD"],
  ETH: ["PriceUSD", "CapMVRVCur", "AdrActCnt", "TxCnt", "FlowInExNtv", "FlowOutExNtv", "SplyExNtv", "CapMrktCurUSD"],
};
const CM_FIELDS = {
  PRICE: "PriceUSD",
  MVRV: "CapMVRVCur",
  ADR_ACT: "AdrActCnt",
  TX_CNT: "TxCnt",
  HASHRATE: "HashRate",
  FLOW_IN_EX: "FlowInExNtv",
  FLOW_OUT_EX: "FlowOutExNtv",
  SUPPLY_EX: "SplyExNtv",
  MKTCAP: "CapMrktCurUSD",
};

export function seriesSource(series) {
  if (SERIES_SOURCES[series]) return SERIES_SOURCES[series];
  const m = /^CM:(BTC|ETH)_(.+)$/.exec(series || "");
  if (m && (CM_FIELDS[m[2]] || m[2] === "REALIZED_PRICE" || m[2] === "NUPL")) {
    return { type: "coinmetrics", asset: m[1], field: m[2] };
  }
  return null;
}

function isFiniteNumber(v) {
  return typeof v === "number" && Number.isFinite(v);
}

function cleanText(v, max) {
  return typeof v === "string" ? v.replace(/[\r\n]+/g, " ").trim().slice(0, max) : "";
}

function cleanTz(v) {
  const tz = cleanText(v, 64);
  if (!tz) return "UTC";
  try {
    new Intl.DateTimeFormat("en-GB", { timeZone: tz });
    return tz;
  } catch {
    return "UTC";
  }
}

/// Validates one synced rule and keeps only the fields the watcher
/// needs. Anything else the client might send is dropped here, so a
/// bug on the computer cannot park extra data in D1.
export function cleanRule(raw) {
  if (!raw || typeof raw !== "object") return null;
  const id = cleanText(raw.id, 160);
  const kind = raw.kind;
  if (!id || !KINDS.has(kind)) return null;
  if (!Number.isSafeInteger(raw.alert_id) || raw.alert_id <= 0) return null;
  const rule = {
    id,
    alert_id: raw.alert_id,
    kind,
    title: cleanText(raw.title, 120) || id,
    body: cleanText(raw.body, 300),
    category: cleanText(raw.category, 32) || "Series",
    priority: PRIORITIES.has(raw.priority) ? raw.priority : "normal",
    freq: FREQS.has(raw.freq) ? raw.freq : "once",
    tf: cleanText(raw.tf, 12) || "1m",
    cooldown_mins: Math.min(10080, Math.max(0, Math.trunc(raw.cooldown_mins || 0))),
    // Only a scheduled event can be announced before it happens, so
    // only "event" keeps a negative offset (minutes before).
    offset_mins:
      kind === "event"
        ? Math.min(10080, Math.max(-10080, Math.trunc(raw.offset_mins || 0)))
        : Math.min(10080, Math.max(0, Math.trunc(raw.offset_mins || 0))),
    expires: isFiniteNumber(raw.expires) ? Math.trunc(raw.expires) : null,
    last_fired: isFiniteNumber(raw.last_fired) ? Math.trunc(raw.last_fired) : null,
    generation: Math.max(0, Math.trunc(raw.generation || 0)),
  };
  if (kind === "price" || kind === "move") {
    const source = raw.source;
    const product = cleanText(raw.product, 32).toUpperCase();
    if (!["binance", "coinbase"].includes(source)) return null;
    if (!/^[A-Z0-9][A-Z0-9._-]{1,31}$/.test(product)) return null;
    if (source === "binance" && product.endsWith(".P")) return null;
    rule.source = source;
    rule.product = product;
    rule.symbol = cleanText(raw.symbol, 48);
  }
  if (kind === "price" || kind === "series") {
    if (!OPS.has(raw.op) || !isFiniteNumber(raw.value)) return null;
    rule.op = raw.op;
    rule.value = raw.value;
  }
  if (kind === "move") {
    if (!["up", "down", "either"].includes(raw.dir) || !isFiniteNumber(raw.pct) || raw.pct <= 0) return null;
    rule.dir = raw.dir;
    rule.pct = raw.pct;
    rule.bars = Math.min(500, Math.max(1, Math.trunc(raw.bars || 1)));
  }
  if (kind === "series" || kind === "new_value" || kind === "stale") {
    const series = cleanText(raw.series, 64);
    if (!seriesSource(series)) return null;
    rule.series = series;
    rule.label = cleanText(raw.label, 120) || series;
  }
  if (kind === "stale") {
    rule.hours = Math.min(8760, Math.max(1, Math.trunc(raw.hours || 48)));
  }
  if (kind === "event") {
    // A scheduled macro event (a central-bank decision, a CPI
    // release, a FRED publication date). The computer syncs the
    // public title, source and instants it already knows; no
    // provider key ever comes with them, so a FRED event is watched
    // from its synced dates only.
    const event = cleanText(raw.event, 64);
    if (!event || !Array.isArray(raw.occurrences)) return null;
    const occurrences = [];
    const seenOccurrences = new Set();
    for (const item of raw.occurrences) {
      if (!item || typeof item !== "object") continue;
      const occId = cleanText(item.id, 128);
      if (!occId || seenOccurrences.has(occId) || !isFiniteNumber(item.at)) continue;
      seenOccurrences.add(occId);
      occurrences.push({ id: occId, at: Math.trunc(item.at), date_only: item.date_only === true });
    }
    occurrences.sort((a, b) => a.at - b.at);
    if (!occurrences.length) return null;
    rule.event = event;
    rule.label = cleanText(raw.label, 120) || event;
    rule.source = cleanText(raw.source, 120);
    rule.tz = cleanTz(raw.tz);
    rule.occurrences = occurrences.slice(0, 12);
    rule.last_event = cleanText(raw.last_event, 128) || null;
    rule.created = isFiniteNumber(raw.created) ? Math.max(0, Math.trunc(raw.created)) : 0;
    // Localized relative-time wording from the computer, with {m}
    // standing for the minutes; the watcher only fills the number.
    rule.rel_before = cleanText(raw.rel_before, 80);
    rule.rel_now = cleanText(raw.rel_now, 80);
    rule.rel_after = cleanText(raw.rel_after, 80);
    rule.date_only_text = cleanText(raw.date_only_text, 80);
  }
  if (kind !== "event" && raw.baseline && typeof raw.baseline === "object") {
    const b = raw.baseline;
    if (isFiniteNumber(b.value)) {
      rule.baseline = {
        value: b.value,
        period: cleanText(b.period, 64) || null,
        updated_ms: isFiniteNumber(b.updated_ms) ? Math.trunc(b.updated_ms) : null,
      };
    }
  }
  return rule;
}

export function cleanSync(raw) {
  if (!raw || raw.version !== VERSION || !Array.isArray(raw.rules)) return null;
  const topic = cleanText(raw.ntfy_topic, 64);
  if (!/^[-_A-Za-z0-9]{20,64}$/.test(topic)) return null;
  const rules = [];
  const seen = new Set();
  for (const item of raw.rules.slice(0, MAX_RULES)) {
    const rule = cleanRule(item);
    if (rule && !seen.has(rule.id)) {
      seen.add(rule.id);
      rules.push(rule);
    }
  }
  return {
    topic,
    ack: Math.max(0, Math.trunc(raw.ack || 0)),
    rules,
  };
}

export function opTest(op, prev, value, level) {
  if (!Number.isFinite(value) || !Number.isFinite(level)) return false;
  if (op === "greater") return value > level;
  if (op === "less") return value < level;
  if (!Number.isFinite(prev)) return false;
  const up = prev <= level && value > level;
  const down = prev >= level && value < level;
  if (op === "crossing_up") return up;
  if (op === "crossing_down") return down;
  return up || down;
}

export function tfMs(tf) {
  const m = /^(\d+)(m|h|D|W|M)$/.exec(tf || "");
  if (!m) return 60_000;
  const n = Number(m[1]);
  return n * { m: 60_000, h: 3_600_000, D: 86_400_000, W: 604_800_000, M: 2_592_000_000 }[m[2]];
}

function cleanFiredEvents(v) {
  if (!Array.isArray(v)) return [];
  return v.filter((x) => typeof x === "string" && x).slice(-16);
}

function initialState(rule, now) {
  const b = rule.baseline || {};
  return {
    prev: Number.isFinite(b.value) ? b.value : null,
    period: b.period || rule.last_event || null,
    period_since: b.updated_ms || now,
    stale_for: null,
    last_fire: rule.last_fired || null,
    fired_bucket: null,
    bucket: null,
    last_in_bucket: null,
    prev_close: null,
    // Scheduled-event occurrences this watcher already announced,
    // so a resync with fresh occurrences never repeats one.
    fired_events: [],
    done: false,
    pending: null,
  };
}

function formatEventWhen(rule, at, dateOnly) {
  const options = {
    timeZone: rule.tz || "UTC",
    day: "2-digit",
    month: "2-digit",
    year: "numeric",
  };
  if (!dateOnly) {
    options.hour = "2-digit";
    options.minute = "2-digit";
    options.hourCycle = "h23";
  }
  let parts;
  try {
    parts = new Intl.DateTimeFormat("en-GB", options).formatToParts(new Date(at));
  } catch {
    parts = new Intl.DateTimeFormat("en-GB", { ...options, timeZone: "UTC" }).formatToParts(new Date(at));
  }
  const part = (type) => parts.find((p) => p.type === type)?.value || "";
  const date = `${part("day")}/${part("month")}/${part("year")}`;
  return dateOnly ? date : `${date} ${part("hour")}:${part("minute")}`;
}

/// The mobile notice for one scheduled event: the public label as
/// title and a minimal body (how long until / since, when it is in
/// the user's own time zone, and the source). A date-only event
/// never pretends to know a time.
export function eventNotice(rule, occurrence, now) {
  const label = rule.label || rule.title || rule.event || "";
  if (occurrence.date_only) {
    const body = [label, formatEventWhen(rule, occurrence.at, true), rule.source, rule.date_only_text]
      .filter(Boolean)
      .join(" · ");
    return { title: label, body };
  }
  let relative = "";
  if (occurrence.at > now) {
    relative = (rule.rel_before || "").replaceAll("{m}", String(Math.round((occurrence.at - now) / 60_000)));
  } else if (now - occurrence.at < 120_000) {
    relative = rule.rel_now || "";
  } else {
    relative = (rule.rel_after || "").replaceAll("{m}", String(Math.round((now - occurrence.at) / 60_000)));
  }
  const body = [relative, formatEventWhen(rule, occurrence.at, false), rule.source].filter(Boolean).join(" · ");
  return { title: label, body };
}

/// Pure rule evaluation, mirroring the desktop engine's semantics as
/// closely as a once-a-minute watcher can: crossings need a previous
/// value, a first series reading never counts as new, stale fires
/// once per stopped stretch, cooldown quiets repeats, and a positive
/// offset holds the notice until it is due. Returns the next state
/// and whether a notice is due now.
export function evaluateRule(rule, stateIn, obs, now) {
  const state = { ...initialState(rule, now), ...(stateIn || {}) };
  state.fired_events = cleanFiredEvents(state.fired_events);
  if (state.done || (rule.expires && now >= rule.expires)) {
    return { fire: false, state, value: obs?.value ?? null, period: obs?.period ?? state.period };
  }
  // A held notice whose time has come fires even if this minute's
  // fetch failed: the event already happened.
  if (state.pending && now >= state.pending.due) {
    const pending = state.pending;
    state.pending = null;
    state.last_fire = now;
    if (rule.freq === "once") state.done = true;
    return {
      fire: true,
      state,
      value: pending.value ?? null,
      period: pending.period,
      occurrence: pending.occurrence || null,
      title: pending.title || null,
      body: pending.body || null,
    };
  }
  if (rule.kind === "event") {
    // A scheduled event needs no observation: its instants were
    // synced from the computer. One held notice at a time, as with
    // every other kind.
    if (state.pending) return { fire: false, state, value: null, period: state.period };
    if (rule.cooldown_mins > 0 && state.last_fire && now - state.last_fire < rule.cooldown_mins * 60_000) {
      return { fire: false, state, value: null, period: state.period };
    }
    const occurrences = [...(rule.occurrences || [])].sort((a, b) => a.at - b.at);
    for (const occurrence of occurrences) {
      const due = occurrence.at + rule.offset_mins * 60_000;
      if (due > now) break;
      // Due before the alert existed: that notice time was already
      // gone when the user created it, so the occurrence is skipped
      // rather than announced late. The same for one past the grace
      // window, one the computer already announced, and one this
      // watcher already announced.
      if (due < (rule.created || 0)) continue;
      if (now > due + EVENT_GRACE_MS) continue;
      if (occurrence.id === rule.last_event) continue;
      if (state.fired_events.includes(occurrence.id)) continue;
      state.fired_events = [...state.fired_events, occurrence.id].slice(-16);
      state.last_fire = now;
      state.period = occurrence.id;
      if (rule.freq === "once") state.done = true;
      const notice = eventNotice(rule, occurrence, now);
      return {
        fire: true,
        state,
        value: null,
        period: occurrence.id,
        occurrence,
        title: notice.title,
        body: notice.body,
      };
    }
    return { fire: false, state, value: null, period: state.period };
  }
  if (!obs || !Number.isFinite(obs.value)) {
    return { fire: false, state, value: null, period: state.period };
  }
  const value = obs.value;
  const period = obs.period || null;
  let hit = false;

  if (rule.kind === "price" || rule.kind === "move") {
    let judged = value;
    let level = rule.value;
    if (rule.kind === "move") {
      if (!Number.isFinite(obs.reference) || obs.reference === 0) {
        return { fire: false, state, value, period };
      }
      const change = (value / obs.reference - 1) * 100;
      judged = rule.dir === "either" ? Math.abs(change) : change;
      level = rule.dir === "down" ? -rule.pct : rule.pct;
    }
    const bucket = Math.floor(now / tfMs(rule.tf));
    if (rule.freq === "once_per_bar_close") {
      if (state.bucket !== null && bucket !== state.bucket && Number.isFinite(state.last_in_bucket)) {
        const op = rule.kind === "move" ? (rule.dir === "down" ? "less" : "greater") : rule.op;
        hit = opTest(op, state.prev_close, state.last_in_bucket, level);
        state.prev_close = state.last_in_bucket;
      }
      state.bucket = bucket;
      state.last_in_bucket = judged;
    } else {
      const op = rule.kind === "move" ? (rule.dir === "down" ? "less" : "greater") : rule.op;
      hit = opTest(op, state.prev, judged, level);
      if (hit && rule.freq === "once_per_bar" && state.fired_bucket === bucket) hit = false;
      if (hit && rule.freq === "every_time" && state.last_fire && now - state.last_fire < 60_000) hit = false;
      if (hit) state.fired_bucket = bucket;
    }
    state.prev = judged;
    state.period = period;
  } else {
    const first = state.period === null;
    const newPeriod = period !== null && state.period !== period;
    if (newPeriod && !first) {
      state.stale_for = null;
      state.period_since = obs.updated_ms || now;
    }
    if (rule.kind === "series") {
      hit = (newPeriod || state.prev !== value) && opTest(rule.op, state.prev, value, rule.value);
    } else if (rule.kind === "new_value") {
      hit = newPeriod && !first;
    } else if (rule.kind === "stale") {
      const since = state.period_since || obs.updated_ms || now;
      hit = now - since >= rule.hours * 3_600_000 && state.stale_for !== period;
      if (hit) state.stale_for = period;
    }
    state.prev = value;
    if (period !== null) state.period = period;
  }

  if (!hit) return { fire: false, state, value, period };
  // One held notice at a time: a second hit while the first waits
  // for its offset (or for a delivery retry) never jumps the queue.
  if (state.pending) return { fire: false, state, value, period };
  if (rule.cooldown_mins > 0 && state.last_fire && now - state.last_fire < rule.cooldown_mins * 60_000) {
    return { fire: false, state, value, period };
  }
  if (rule.offset_mins > 0 && !state.pending) {
    state.pending = { due: now + rule.offset_mins * 60_000, value, period };
    return { fire: false, state, value, period };
  }
  state.last_fire = now;
  if (rule.freq === "once") state.done = true;
  return { fire: true, state, value, period };
}

function ntfyPriority(priority) {
  return { low: "2", normal: "3", high: "4", urgent: "5" }[priority] || "3";
}

function ntfyTags(rule) {
  const icon = {
    urgent: "rotating_light",
    high: "warning",
    normal: "chart_with_upwards_trend",
    low: "information_source",
  }[rule.priority] || "chart_with_upwards_trend";
  const category = (rule.category || "").replace(/[^A-Za-z0-9_-]/g, "");
  return category ? `${icon},${category}` : icon;
}

export async function sendNtfy(topic, rule, value, fetchFn = fetch, notice = null) {
  // A scheduled event carries its own title and body, built when it
  // fired (and kept verbatim across a delivery retry).
  const event =
    rule.kind === "event" && notice?.occurrence && !notice.body
      ? eventNotice(rule, notice.occurrence, notice.now ?? Date.now())
      : null;
  const title = notice?.title || event?.title || (rule.kind === "event" ? rule.label || rule.title : rule.title);
  let text;
  if (notice?.body || event) {
    text = notice?.body || event.body;
  } else {
    const body = rule.body || rule.title;
    text = Number.isFinite(value) ? `${body} (${trimNumber(value)})` : body;
  }
  const res = await fetchFn(`https://ntfy.sh/${topic}`, {
    method: "POST",
    headers: {
      Title: String(title).slice(0, 120),
      Priority: ntfyPriority(rule.priority),
      Tags: ntfyTags(rule),
    },
    body: String(text).slice(0, 500),
  });
  if (!res.ok) throw new Error(`ntfy HTTP ${res.status}`);
}

export function trimNumber(v) {
  if (!Number.isFinite(v)) return "";
  return String(Number(v.toFixed(8)));
}

// ------------------------------------------------------------ sources

async function getJson(url, fetchFn) {
  const res = await fetchFn(url, { headers: { Accept: "application/json" } });
  if (!res.ok) throw new Error(`HTTP ${res.status}`);
  return res.json();
}

async function getText(url, fetchFn) {
  const res = await fetchFn(url, { headers: { Accept: "text/csv" } });
  if (!res.ok) throw new Error(`HTTP ${res.status}`);
  return res.text();
}

export function parseCsvSeries(text) {
  const lines = text.trim().split(/\r?\n/).filter(Boolean);
  if (lines.length < 2) return null;
  const split = (line) => line.split(",").map((x) => x.trim().replace(/^"|"$/g, ""));
  const head = split(lines[0]).map((x) => x.toUpperCase());
  const ti = head.findIndex((x) => ["TIME_PERIOD", "TIME", "DATE"].includes(x));
  const vi = head.findIndex((x) => ["OBS_VALUE", "VALUE"].includes(x));
  if (ti < 0 || vi < 0) return null;
  let best = null;
  for (const line of lines.slice(1)) {
    const cols = split(line);
    const value = Number(cols[vi]);
    if (cols[ti] && Number.isFinite(value) && (!best || cols[ti] > best.period)) {
      best = { value, period: cols[ti] };
    }
  }
  return best;
}

export function parseCoinMetrics(json, asset, field) {
  const rows = Array.isArray(json?.data) ? json.data : [];
  let best = null;
  for (const row of rows) {
    const period = String(row.time || "").slice(0, 10);
    if (!period) continue;
    let value = null;
    if (field === "REALIZED_PRICE") {
      const price = Number(row.PriceUSD);
      const mvrv = Number(row.CapMVRVCur);
      if (Number.isFinite(price) && Number.isFinite(mvrv) && mvrv !== 0) value = price / mvrv;
    } else if (field === "NUPL") {
      const mvrv = Number(row.CapMVRVCur);
      if (Number.isFinite(mvrv) && mvrv !== 0) value = 1 - 1 / mvrv;
    } else {
      value = Number(row[CM_FIELDS[field]]);
    }
    if (Number.isFinite(value) && (!best || period > best.period)) best = { value, period };
  }
  return best;
}

function coinbaseGranularity(tf) {
  const secs = Math.round(tfMs(tf) / 1000);
  return [60, 300, 900, 3600, 21600, 86400].includes(secs) ? secs : null;
}

function binanceInterval(tf) {
  // OpenDesk writes 1D/1W; Binance writes 1d/1w.
  const interval = { "1D": "1d", "3D": "3d", "1W": "1w" }[tf] || tf;
  return ["1m", "3m", "5m", "15m", "30m", "1h", "2h", "4h", "6h", "8h", "12h", "1d", "3d", "1w", "1M"].includes(interval)
    ? interval
    : null;
}

/// Fetches observations for every rule that is due, grouped by
/// source. `budget` caps subrequests well inside the free plan's 50.
export async function fetchObservations(rules, now, fetchFn = fetch, includeSeries = true) {
  const out = new Map();
  let used = 0;
  const spend = () => {
    if (used >= MAX_FETCHES) return false;
    used += 1;
    return true;
  };

  const binance = [...new Set(rules.filter((r) => (r.kind === "price" || r.kind === "move") && r.source === "binance").map((r) => r.product))];
  if (binance.length && spend()) {
    try {
      const symbols = encodeURIComponent(JSON.stringify(binance));
      const rows = await getJson(`https://data-api.binance.vision/api/v3/ticker/price?symbols=${symbols}`, fetchFn);
      const prices = new Map((Array.isArray(rows) ? rows : [rows]).map((r) => [r.symbol, Number(r.price)]));
      for (const rule of rules.filter((r) => (r.kind === "price" || r.kind === "move") && r.source === "binance")) {
        const value = prices.get(rule.product);
        if (Number.isFinite(value)) out.set(rule.id, { value, period: null, updated_ms: now });
      }
    } catch {
      // A source being down leaves rules unevaluated this minute;
      // it never invents a value.
    }
  }

  for (const rule of rules.filter((r) => (r.kind === "price" || r.kind === "move") && r.source === "coinbase")) {
    if (!spend()) break;
    try {
      const row = await getJson(
        `https://api.exchange.coinbase.com/products/${encodeURIComponent(rule.product)}/ticker`,
        fetchFn,
      );
      const value = Number(row.price);
      if (Number.isFinite(value)) out.set(rule.id, { value, period: null, updated_ms: now });
    } catch {}
  }

  // Percentage moves need the close `bars` bars back.
  for (const rule of rules.filter((r) => r.kind === "move" && out.has(r.id))) {
    if (!spend()) break;
    try {
      let closes = null;
      if (rule.source === "binance") {
        const interval = binanceInterval(rule.tf);
        if (!interval) continue;
        const rows = await getJson(
          `https://data-api.binance.vision/api/v3/klines?symbol=${encodeURIComponent(rule.product)}&interval=${interval}&limit=${rule.bars + 2}`,
          fetchFn,
        );
        closes = rows.map((r) => Number(r[4]));
      } else {
        const granularity = coinbaseGranularity(rule.tf);
        if (!granularity) continue;
        const rows = await getJson(
          `https://api.exchange.coinbase.com/products/${encodeURIComponent(rule.product)}/candles?granularity=${granularity}`,
          fetchFn,
        );
        closes = rows.slice(0, rule.bars + 2).reverse().map((r) => Number(r[4]));
      }
      const reference = closes?.[closes.length - 1 - rule.bars];
      if (Number.isFinite(reference)) out.get(rule.id).reference = reference;
    } catch {}
  }

  if (includeSeries) {
    const seriesRules = rules.filter((r) => r.series);
    const bySeries = new Map();
    for (const rule of seriesRules) {
      if (!bySeries.has(rule.series)) bySeries.set(rule.series, []);
      bySeries.get(rule.series).push(rule);
    }
    const cmAssets = new Set();
    for (const [series, group] of bySeries) {
      const source = seriesSource(series);
      if (!source) continue;
      if (source.type === "coinmetrics") {
        cmAssets.add(source.asset);
        continue;
      }
      if (!spend()) break;
      try {
        const obs = parseCsvSeries(await getText(source.url, fetchFn));
        if (obs) for (const rule of group) out.set(rule.id, { ...obs, updated_ms: now });
      } catch {}
    }
    for (const asset of cmAssets) {
      if (!spend()) break;
      try {
        const start = new Date(now - 10 * 86_400_000).toISOString().slice(0, 10);
        const metrics = CM_METRICS[asset].join(",");
        const json = await getJson(
          `https://community-api.coinmetrics.io/v4/timeseries/asset-metrics?assets=${asset.toLowerCase()}&metrics=${metrics}&frequency=1d&page_size=20&paging_from=start&start_time=${start}`,
          fetchFn,
        );
        for (const rule of seriesRules.filter((r) => seriesSource(r.series)?.asset === asset)) {
          const obs = parseCoinMetrics(json, asset, seriesSource(rule.series).field);
          if (obs) out.set(rule.id, { ...obs, updated_ms: now });
        }
      } catch {}
    }
  }
  return out;
}

// ------------------------------------------------------------ storage

const SCHEMA = [
  `CREATE TABLE IF NOT EXISTS watcher_state (
     id INTEGER PRIMARY KEY CHECK (id = 1),
     last_seen INTEGER NOT NULL DEFAULT 0,
     series_checked INTEGER NOT NULL DEFAULT 0,
     ntfy_topic TEXT NOT NULL DEFAULT ''
   )`,
  `CREATE TABLE IF NOT EXISTS watcher_rules (
     id TEXT PRIMARY KEY,
     rule_json TEXT NOT NULL,
     state_json TEXT NOT NULL DEFAULT '{}'
   )`,
  `CREATE TABLE IF NOT EXISTS watcher_events (
     id INTEGER PRIMARY KEY AUTOINCREMENT,
     alert_id INTEGER NOT NULL,
     rule_id TEXT NOT NULL,
     fired_at INTEGER NOT NULL,
     value REAL,
     period TEXT
   )`,
];

let schemaReady = null;
export async function ensureSchema(db) {
  // Once per isolate: the schema statements are writes, and the
  // free D1 budget is better spent on heartbeats and rule state.
  schemaReady ??= (async () => {
    for (const sql of SCHEMA) await db.prepare(sql).run();
    await db.prepare("INSERT OR IGNORE INTO watcher_state (id) VALUES (1)").run();
  })();
  return schemaReady;
}

async function loadState(db) {
  const row = await db.prepare("SELECT last_seen, series_checked, ntfy_topic FROM watcher_state WHERE id = 1").first();
  return row || { last_seen: 0, series_checked: 0, ntfy_topic: "" };
}

async function loadRules(db) {
  const { results } = await db.prepare("SELECT id, rule_json, state_json FROM watcher_rules").all();
  return (results || []).map((row) => ({
    rule: JSON.parse(row.rule_json),
    state: JSON.parse(row.state_json || "{}"),
  }));
}

function sameRule(a, b) {
  const strip = (r) => {
    const { baseline, last_fired, ...rest } = r || {};
    return JSON.stringify(rest);
  };
  return strip(a) === strip(b);
}

export async function handleSync(db, raw, now) {
  const sync = cleanSync(raw);
  if (!sync) return null;
  await ensureSchema(db);
  const existing = new Map((await loadRules(db)).map((x) => [x.rule.id, x]));
  const statements = [
    db.prepare("UPDATE watcher_state SET last_seen = ?, ntfy_topic = ? WHERE id = 1").bind(now, sync.topic),
  ];
  const keep = new Set();
  for (const rule of sync.rules) {
    keep.add(rule.id);
    const old = existing.get(rule.id);
    // A changed rule starts afresh; an unchanged heartbeat keeps the
    // watcher's memory, which is what stops duplicate notices.
    let state = old && sameRule(old.rule, rule) ? old.state : initialState(rule, now);
    if (old && rule.kind === "event" && state !== old.state) {
      // Fresh occurrences for a scheduled event must not resurrect
      // one this watcher already announced while the computer was
      // off.
      state = { ...state, fired_events: cleanFiredEvents(old.state?.fired_events) };
    }
    // An unchanged heartbeat writes nothing for this rule.
    if (old && JSON.stringify(old.rule) === JSON.stringify(rule)) continue;
    statements.push(
      db
        .prepare(
          "INSERT INTO watcher_rules (id, rule_json, state_json) VALUES (?, ?, ?) " +
            "ON CONFLICT(id) DO UPDATE SET rule_json = excluded.rule_json, state_json = excluded.state_json",
        )
        .bind(rule.id, JSON.stringify(rule), JSON.stringify(state)),
    );
  }
  for (const id of existing.keys()) {
    if (!keep.has(id)) statements.push(db.prepare("DELETE FROM watcher_rules WHERE id = ?").bind(id));
  }
  // Events the computer has acknowledged can go; the rest are the
  // hand-back that stops it firing the same alert again.
  statements.push(db.prepare("DELETE FROM watcher_events WHERE id <= ?").bind(sync.ack));
  await db.batch(statements);
  const { results } = await db
    .prepare("SELECT id, alert_id, rule_id, fired_at, value, period FROM watcher_events WHERE id > ? ORDER BY id LIMIT 100")
    .bind(sync.ack)
    .all();
  // Notices the watcher has already decided to send at a set time
  // (a positive offset, or a delivery retry). The computer holds
  // those alerts back locally until then, so the same event cannot
  // be announced twice when it comes back before the notice is due.
  const held = [];
  for (const rule of sync.rules) {
    const old = existing.get(rule.id);
    const pending = old && sameRule(old.rule, rule) ? old.state?.pending : null;
    if (pending && Number.isFinite(pending.due)) {
      held.push({ alert_id: rule.alert_id, rule_id: rule.id, due: pending.due });
    }
  }
  return {
    ok: true,
    version: VERSION,
    server_time: now,
    rules: sync.rules.length,
    events: results || [],
    held,
  };
}

export async function runCron(db, now, fetchFn = fetch) {
  await ensureSchema(db);
  const state = await loadState(db);
  if (!state.ntfy_topic) return { skipped: "not-set-up", fired: 0 };
  const stored = await loadRules(db);
  if (!stored.length) return { skipped: "no-rules", fired: 0 };
  const alive = now - state.last_seen < PC_ALIVE_MS;
  // While the computer is alive it owns evaluation. The one thing
  // the watcher still sends then is a notice it had already held
  // for its offset (or a delivery retry) before the computer came
  // back: the computer is told about it on sync and holds that
  // alert back, so it is announced exactly once, by the watcher.
  const includeSeries = !alive && now - state.series_checked >= SERIES_EVERY_MS;
  const observations = alive
    ? new Map()
    : await fetchObservations(
        stored.map((x) => x.rule),
        now,
        fetchFn,
        includeSeries,
      );
  const statements = [];
  if (includeSeries) {
    statements.push(db.prepare("UPDATE watcher_state SET series_checked = ? WHERE id = 1").bind(now));
  }
  let fired = 0;
  for (const { rule, state: ruleState } of stored) {
    // A scheduled event needs no observation, so the empty
    // observation map does not keep it quiet while the computer is
    // alive; only a held notice already due may go out then.
    if (alive && rule.kind === "event" && !(ruleState?.pending && now >= ruleState.pending.due)) continue;
    const result = evaluateRule(rule, ruleState, observations.get(rule.id), now);
    let nextState = result.state;
    if (result.fire) {
      try {
        await sendNtfy(state.ntfy_topic, rule, result.value, fetchFn, { ...result, now });
        fired += 1;
        statements.push(
          db
            .prepare("INSERT INTO watcher_events (alert_id, rule_id, fired_at, value, period) VALUES (?, ?, ?, ?, ?)")
            .bind(rule.alert_id, rule.id, now, result.value, result.period),
        );
      } catch {
        // Delivery failed: hold the notice for the next minute
        // instead of losing a crossing that already happened.
        nextState = {
          ...result.state,
          done: false,
          pending: {
            due: now + 60_000,
            value: result.value,
            period: result.period,
            occurrence: result.occurrence || null,
            title: result.title || null,
            body: result.body || null,
          },
        };
      }
    }
    if (JSON.stringify(nextState) !== JSON.stringify(ruleState)) {
      statements.push(
        db.prepare("UPDATE watcher_rules SET state_json = ? WHERE id = ?").bind(JSON.stringify(nextState), rule.id),
      );
    }
  }
  if (statements.length) await db.batch(statements);
  return { skipped: alive ? "computer-alive" : null, fired };
}

// ------------------------------------------------------------ HTTP

function json(body, status = 200) {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "Content-Type": "application/json", "Cache-Control": "no-store" },
  });
}

export function secretMatches(given, expected) {
  if (!given || !expected || given.length !== expected.length) return false;
  let diff = 0;
  for (let i = 0; i < given.length; i += 1) diff |= given.charCodeAt(i) ^ expected.charCodeAt(i);
  return diff === 0;
}

export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    if (request.method === "GET" && (url.pathname === "/" || url.pathname === "/health")) {
      return json({ ok: true, service: "opendesk-watcher", version: VERSION });
    }
    if (request.method !== "POST" || url.pathname !== "/sync") {
      return json({ ok: false, error: "not found" }, 404);
    }
    if (!env.WATCHER_SECRET || !env.DB) {
      return json({ ok: false, error: "watcher is not set up" }, 503);
    }
    if (!secretMatches(request.headers.get("X-OpenDesk-Secret") || "", env.WATCHER_SECRET)) {
      return json({ ok: false, error: "unauthorized" }, 401);
    }
    const length = Number(request.headers.get("Content-Length") || 0);
    if (length > MAX_BODY_BYTES) return json({ ok: false, error: "too large" }, 413);
    let raw;
    try {
      raw = await request.json();
    } catch {
      return json({ ok: false, error: "bad json" }, 400);
    }
    const result = await handleSync(env.DB, raw, Date.now());
    if (!result) return json({ ok: false, error: "bad sync payload" }, 400);
    return json(result);
  },

  async scheduled(_controller, env, ctx) {
    if (!env.DB) return;
    ctx.waitUntil(runCron(env.DB, Date.now()));
  },
};
