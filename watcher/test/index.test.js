import assert from "node:assert/strict";
import test from "node:test";

import {
  cleanRule,
  cleanSync,
  evaluateRule,
  handleSync,
  parseCoinMetrics,
  parseCsvSeries,
  runCron,
  secretMatches,
} from "../src/index.js";

const TOPIC = `opendesk-${"a".repeat(32)}`;
const NOW = Date.UTC(2026, 11, 22, 21, 0, 0);

function priceRule(extra = {}) {
  return cleanRule({
    id: "7:BINANCE:BTCUSDT",
    alert_id: 7,
    kind: "price",
    title: "BTCUSDT",
    body: "BTCUSDT — Price crossing up 100000",
    category: "Crypto",
    priority: "high",
    freq: "once",
    tf: "1m",
    source: "binance",
    product: "BTCUSDT",
    symbol: "BINANCE:BTCUSDT",
    op: "crossing_up",
    value: 100000,
    ...extra,
  });
}

const EVENT_AT = Date.UTC(2026, 11, 23, 19, 0, 0); // 20:00 in Madrid

function eventRule(extra = {}) {
  return cleanRule({
    id: "11:FED:FOMC",
    alert_id: 11,
    kind: "event",
    title: "Decisión de tipos de la Fed",
    body: "",
    category: "Macro",
    priority: "high",
    freq: "every_time",
    tf: "1m",
    offset_mins: -30,
    event: "FED:FOMC",
    label: "Decisión de tipos de la Fed",
    source: "Reserva Federal",
    tz: "Europe/Madrid",
    occurrences: [{ id: "2026-12-23", at: EVENT_AT, date_only: false }],
    last_event: null,
    created: EVENT_AT - 7 * 86_400_000,
    rel_before: "en {m} min",
    rel_now: "ahora",
    rel_after: "hace {m} min",
    date_only_text: "solo fecha, sin hora",
    ...extra,
  });
}

class FakeStatement {
  constructor(db, sql) {
    this.db = db;
    this.sql = sql.replace(/\s+/g, " ").trim();
    this.args = [];
  }
  bind(...args) {
    this.args = args;
    return this;
  }
  async run() {
    this.db.execute(this.sql, this.args);
    return { success: true };
  }
  async first() {
    return this.db.query(this.sql, this.args)[0] || null;
  }
  async all() {
    return { results: this.db.query(this.sql, this.args) };
  }
}

class FakeDb {
  constructor() {
    this.state = { last_seen: 0, series_checked: 0, ntfy_topic: "" };
    this.rules = new Map();
    this.events = [];
    this.nextEvent = 1;
  }
  prepare(sql) {
    return new FakeStatement(this, sql);
  }
  async batch(statements) {
    for (const statement of statements) await statement.run();
    return statements.map(() => ({ success: true }));
  }
  execute(sql, args) {
    if (sql.startsWith("CREATE TABLE") || sql.startsWith("INSERT OR IGNORE")) return;
    if (sql.startsWith("UPDATE watcher_state SET last_seen")) {
      this.state.last_seen = args[0];
      this.state.ntfy_topic = args[1];
    } else if (sql.startsWith("UPDATE watcher_state SET series_checked")) {
      this.state.series_checked = args[0];
    } else if (sql.startsWith("INSERT INTO watcher_rules")) {
      this.rules.set(args[0], { id: args[0], rule_json: args[1], state_json: args[2] });
    } else if (sql.startsWith("DELETE FROM watcher_rules")) {
      this.rules.delete(args[0]);
    } else if (sql.startsWith("DELETE FROM watcher_events")) {
      this.events = this.events.filter((e) => e.id > args[0]);
    } else if (sql.startsWith("INSERT INTO watcher_events")) {
      this.events.push({
        id: this.nextEvent++,
        alert_id: args[0],
        rule_id: args[1],
        fired_at: args[2],
        value: args[3],
        period: args[4],
      });
    } else if (sql.startsWith("UPDATE watcher_rules SET state_json")) {
      const row = this.rules.get(args[1]);
      if (row) row.state_json = args[0];
    } else {
      throw new Error(`unexpected SQL: ${sql}`);
    }
  }
  query(sql, args) {
    if (sql.startsWith("SELECT last_seen")) return [{ ...this.state }];
    if (sql.startsWith("SELECT id, rule_json")) return [...this.rules.values()];
    if (sql.startsWith("SELECT id, alert_id")) return this.events.filter((e) => e.id > args[0]);
    throw new Error(`unexpected query: ${sql}`);
  }
}

function syncPayload(rules, ack = 0) {
  return { version: 1, ntfy_topic: TOPIC, ack, rules };
}

test("cleanRule keeps only the minimal rule and rejects computer-only sources", () => {
  const rule = priceRule({
    message: "my private note",
    webhook: "https://example.invalid/secret",
    name: "my position",
    list: { name: "mine", symbols: [] },
    sym: { id: "BINANCE:BTCUSDT" },
  });
  assert.equal(rule.message, undefined);
  assert.equal(rule.webhook, undefined);
  assert.equal(rule.name, undefined);
  assert.equal(rule.list, undefined);
  assert.equal(rule.sym, undefined);
  assert.equal(priceRule({ product: "BTCUSDT.P" }), null);
  assert.equal(
    cleanRule({ id: "1", alert_id: 1, kind: "series", series: "FRED:DGS10", op: "greater", value: 4 }),
    null,
  );
  assert.equal(
    cleanRule({ id: "1", alert_id: 1, kind: "series", series: "BGEO:BTC_SOPR", op: "greater", value: 1 }),
    null,
  );
  assert.equal(cleanSync({ version: 1, ntfy_topic: "short", rules: [] }), null);
  assert.equal(secretMatches("abc", "abc"), true);
  assert.equal(secretMatches("abc", "abd"), false);
});

test("price crossings need a previous value and once means once", () => {
  const rule = priceRule();
  let result = evaluateRule(rule, null, { value: 100001 }, NOW);
  assert.equal(result.fire, false);
  result = evaluateRule(rule, result.state, { value: 99999 }, NOW + 60_000);
  assert.equal(result.fire, false);
  result = evaluateRule(rule, result.state, { value: 100001 }, NOW + 120_000);
  assert.equal(result.fire, true);
  assert.equal(result.state.done, true);
  result = evaluateRule(rule, result.state, { value: 99999 }, NOW + 180_000);
  result = evaluateRule(rule, result.state, { value: 100002 }, NOW + 240_000);
  assert.equal(result.fire, false);
});

test("cooldown, offset and a held notice are honoured without queue jumping", () => {
  const rule = priceRule({ freq: "every_time", op: "greater", cooldown_mins: 10, offset_mins: 15 });
  let result = evaluateRule(rule, null, { value: 100001 }, NOW);
  assert.equal(result.fire, false);
  assert.equal(result.state.pending.due, NOW + 15 * 60_000);
  result = evaluateRule(rule, result.state, { value: 100002 }, NOW + 60_000);
  assert.equal(result.fire, false);
  assert.equal(result.state.pending.due, NOW + 15 * 60_000);
  result = evaluateRule(rule, result.state, null, NOW + 15 * 60_000);
  assert.equal(result.fire, true);
  result = evaluateRule(rule, result.state, { value: 100003 }, NOW + 16 * 60_000);
  assert.equal(result.fire, false);
  assert.equal(result.state.pending, null);
});

test("move, bar close, new value and stale follow desktop semantics", () => {
  const move = cleanRule({
    id: "8:BINANCE:ETHUSDT",
    alert_id: 8,
    kind: "move",
    source: "binance",
    product: "ETHUSDT",
    dir: "down",
    pct: 5,
    bars: 1,
    tf: "1D",
    freq: "once",
  });
  assert.equal(evaluateRule(move, null, { value: 94, reference: 100 }, NOW).fire, true);

  const close = priceRule({ freq: "once_per_bar_close", tf: "1h" });
  let result = evaluateRule(close, null, { value: 99999 }, NOW);
  result = evaluateRule(close, result.state, { value: 99998 }, NOW + 30 * 60_000);
  assert.equal(result.fire, false);
  result = evaluateRule(close, result.state, { value: 100001 }, NOW + 61 * 60_000);
  assert.equal(result.fire, false);
  result = evaluateRule(close, result.state, { value: 100002 }, NOW + 122 * 60_000);
  assert.equal(result.fire, true);

  const fresh = cleanRule({
    id: "9:ECB:DFR",
    alert_id: 9,
    kind: "new_value",
    series: "ECB:DFR",
    baseline: { value: 2, period: "2026-12-01", updated_ms: NOW },
  });
  result = evaluateRule(fresh, null, { value: 2, period: "2026-12-01" }, NOW);
  assert.equal(result.fire, false);
  result = evaluateRule(fresh, result.state, { value: 1.75, period: "2027-01-01" }, NOW + 60_000);
  assert.equal(result.fire, true);

  const stale = cleanRule({
    id: "10:ESTAT:HICP_ES",
    alert_id: 10,
    kind: "stale",
    series: "ESTAT:HICP_ES",
    hours: 48,
    baseline: { value: 2.1, period: "2026-11", updated_ms: NOW },
  });
  result = evaluateRule(stale, null, { value: 2.1, period: "2026-11" }, NOW + 47 * 3_600_000);
  assert.equal(result.fire, false);
  result = evaluateRule(stale, result.state, { value: 2.1, period: "2026-11" }, NOW + 49 * 3_600_000);
  assert.equal(result.fire, true);
  result = evaluateRule(stale, result.state, { value: 2.1, period: "2026-11" }, NOW + 50 * 3_600_000);
  assert.equal(result.fire, false);
});

test("series parsers read ECB/Eurostat CSV and derive Coin Metrics values", () => {
  assert.deepEqual(
    parseCsvSeries("TIME_PERIOD,OBS_VALUE\n2026-11,2.1\n2026-12,2.0\n"),
    { value: 2, period: "2026-12" },
  );
  const json = {
    data: [
      { time: "2026-12-21T00:00:00Z", PriceUSD: "100000", CapMVRVCur: "2" },
      { time: "2026-12-22T00:00:00Z", PriceUSD: "110000", CapMVRVCur: "2.2" },
    ],
  };
  const realized = parseCoinMetrics(json, "BTC", "REALIZED_PRICE");
  assert.equal(realized.period, "2026-12-22");
  assert.ok(Math.abs(realized.value - 50000) < 1e-6);
  assert.ok(Math.abs(parseCoinMetrics(json, "BTC", "NUPL").value - (1 - 1 / 2.2)) < 1e-12);
});

test("sync heartbeat preserves watcher memory and returns unacknowledged events", async () => {
  const db = new FakeDb();
  const rule = priceRule();
  await handleSync(db, syncPayload([rule]), NOW);
  const row = db.rules.get(rule.id);
  const state = JSON.parse(row.state_json);
  state.prev = 99999;
  state.pending = { due: NOW + 900_000, value: 100001, period: null };
  row.state_json = JSON.stringify(state);
  db.events.push({ id: 4, alert_id: 7, rule_id: rule.id, fired_at: NOW, value: 100001, period: null });
  db.nextEvent = 5;

  const reply = await handleSync(db, syncPayload([rule], 0), NOW + 60_000);
  assert.equal(JSON.parse(db.rules.get(rule.id).state_json).prev, 99999);
  assert.equal(reply.events.length, 1);
  assert.deepEqual(reply.held, [{ alert_id: 7, rule_id: rule.id, due: NOW + 900_000 }]);

  const acked = await handleSync(db, syncPayload([], 4), NOW + 120_000);
  assert.equal(acked.events.length, 0);
  assert.equal(db.rules.size, 0);
  assert.equal(db.events.length, 0);
});

test("cron stays quiet while the computer is alive, then takes over and records the event", async () => {
  const db = new FakeDb();
  const rule = priceRule({ op: "greater" });
  await handleSync(db, syncPayload([rule]), NOW);
  const calls = [];
  const fetchFn = async (url, options = {}) => {
    calls.push({ url: String(url), options });
    if (String(url).includes("binance.vision")) {
      return Response.json([{ symbol: "BTCUSDT", price: "100001" }]);
    }
    if (String(url).startsWith("https://ntfy.sh/")) return new Response("ok");
    throw new Error(`unexpected fetch ${url}`);
  };

  let result = await runCron(db, NOW + 60_000, fetchFn);
  assert.equal(result.skipped, "computer-alive");
  assert.equal(calls.length, 0);

  result = await runCron(db, NOW + 4 * 60_000, fetchFn);
  assert.equal(result.fired, 1);
  assert.equal(db.events.length, 1);
  assert.equal(db.events[0].alert_id, 7);
  assert.ok(calls.some((c) => c.url.startsWith(`https://ntfy.sh/${TOPIC}`)));

  // The same crossing is not announced again on the next minute.
  result = await runCron(db, NOW + 5 * 60_000, fetchFn);
  assert.equal(result.fired, 0);
  assert.equal(db.events.length, 1);
});

test("a failed ntfy delivery is held and retried, not lost or duplicated", async () => {
  const db = new FakeDb();
  const rule = priceRule({ op: "greater" });
  await handleSync(db, syncPayload([rule]), NOW);
  let ntfyCalls = 0;
  const fetchFn = async (url) => {
    if (String(url).includes("binance.vision")) {
      return Response.json([{ symbol: "BTCUSDT", price: "100001" }]);
    }
    ntfyCalls += 1;
    return ntfyCalls === 1 ? new Response("down", { status: 503 }) : new Response("ok");
  };
  let result = await runCron(db, NOW + 4 * 60_000, fetchFn);
  assert.equal(result.fired, 0);
  assert.equal(db.events.length, 0);
  assert.ok(JSON.parse(db.rules.get(rule.id).state_json).pending);
  result = await runCron(db, NOW + 5 * 60_000, fetchFn);
  assert.equal(result.fired, 1);
  assert.equal(db.events.length, 1);
  assert.equal(ntfyCalls, 2);
});

test("scheduled events fire before, at and after, with a body in the user's time zone", () => {
  const before = eventRule();
  assert.equal(evaluateRule(before, null, null, EVENT_AT - 31 * 60_000).fire, false);
  let result = evaluateRule(before, null, null, EVENT_AT - 30 * 60_000);
  assert.equal(result.fire, true);
  assert.equal(result.period, "2026-12-23");
  assert.equal(result.occurrence.at, EVENT_AT);
  assert.equal(result.title, "Decisión de tipos de la Fed");
  assert.equal(result.body, "en 30 min · 23/12/2026 20:00 · Reserva Federal");

  const atTime = eventRule({ offset_mins: 0 });
  assert.equal(evaluateRule(atTime, null, null, EVENT_AT - 60_000).fire, false);
  result = evaluateRule(atTime, null, null, EVENT_AT);
  assert.equal(result.fire, true);
  assert.equal(result.body, "ahora · 23/12/2026 20:00 · Reserva Federal");

  const after = eventRule({ offset_mins: 60 });
  assert.equal(evaluateRule(after, null, null, EVENT_AT + 59 * 60_000).fire, false);
  result = evaluateRule(after, null, null, EVENT_AT + 60 * 60_000);
  assert.equal(result.fire, true);
  assert.equal(result.body, "hace 60 min · 23/12/2026 20:00 · Reserva Federal");
});

test("event grace is 12 hours and an alert created after its notice time skips that occurrence", () => {
  const rule = eventRule({ offset_mins: 0 });
  assert.equal(evaluateRule(rule, null, null, EVENT_AT + 12 * 3_600_000).fire, true);
  assert.equal(evaluateRule(rule, null, null, EVENT_AT + 12 * 3_600_000 + 60_000).fire, false);

  const late = eventRule({ offset_mins: -30, created: EVENT_AT - 29 * 60_000 });
  assert.equal(evaluateRule(late, null, null, EVENT_AT - 29 * 60_000).fire, false);
  assert.equal(evaluateRule(late, null, null, EVENT_AT).fire, false);
  const onTime = eventRule({ offset_mins: -30, created: EVENT_AT - 30 * 60_000 });
  assert.equal(evaluateRule(onTime, null, null, EVENT_AT - 30 * 60_000).fire, true);
});

test("an occurrence is announced once, the next one still fires, and last_event is respected", () => {
  const second = EVENT_AT + 42 * 86_400_000;
  const rule = eventRule({
    offset_mins: 0,
    occurrences: [
      { id: "2026-12-23", at: EVENT_AT, date_only: false },
      { id: "2027-02-03", at: second, date_only: false },
    ],
  });
  let result = evaluateRule(rule, null, null, EVENT_AT);
  assert.equal(result.fire, true);
  assert.deepEqual(result.state.fired_events, ["2026-12-23"]);
  result = evaluateRule(rule, result.state, null, EVENT_AT + 60_000);
  assert.equal(result.fire, false);
  result = evaluateRule(rule, result.state, null, second);
  assert.equal(result.fire, true);
  assert.equal(result.period, "2027-02-03");

  const already = eventRule({
    offset_mins: 0,
    last_event: "2026-12-23",
    occurrences: [
      { id: "2026-12-23", at: EVENT_AT, date_only: false },
      { id: "2027-02-03", at: second, date_only: false },
    ],
  });
  result = evaluateRule(already, null, null, EVENT_AT);
  assert.equal(result.fire, false);
  result = evaluateRule(already, result.state, null, second);
  assert.equal(result.fire, true);
  assert.equal(result.period, "2027-02-03");

  const once = eventRule({ offset_mins: 0, freq: "once" });
  result = evaluateRule(once, null, null, EVENT_AT);
  assert.equal(result.fire, true);
  assert.equal(result.state.done, true);
});

test("date-only events announce the date without inventing a time", () => {
  const rule = eventRule({
    offset_mins: 0,
    event: "FRED:Consumer Price Index",
    label: "IPC de EE. UU. (FRED)",
    source: "FRED",
    occurrences: [{ id: "2026-12-24", at: Date.UTC(2026, 11, 23, 23, 0, 0), date_only: true }],
  });
  const result = evaluateRule(rule, null, null, Date.UTC(2026, 11, 23, 23, 0, 0));
  assert.equal(result.fire, true);
  assert.equal(result.title, "IPC de EE. UU. (FRED)");
  assert.equal(result.body, "IPC de EE. UU. (FRED) · 24/12/2026 · FRED · solo fecha, sin hora");
});

test("cleanRule trims event rules, caps occurrences and keeps negative offsets event-only", () => {
  const rule = eventRule({
    message: "my private note",
    fred_api_key: "secret",
    baseline: { value: 1, period: "x" },
    occurrences: [{ id: " 2026-12-23 ", at: EVENT_AT, date_only: false, extra: "drop me" }],
  });
  assert.equal(rule.message, undefined);
  assert.equal(rule.fred_api_key, undefined);
  assert.equal(rule.baseline, undefined);
  assert.deepEqual(rule.occurrences, [{ id: "2026-12-23", at: EVENT_AT, date_only: false }]);

  assert.equal(eventRule({ occurrences: [] }), null);
  assert.equal(eventRule({ occurrences: [{ id: "", at: EVENT_AT }] }), null);
  assert.equal(eventRule({ occurrences: [{ id: "x", at: "soon" }] }), null);
  assert.equal(eventRule({ occurrences: undefined }), null);

  const many = eventRule({
    occurrences: Array.from({ length: 15 }, (_, i) => ({
      id: `occ-${i}`,
      at: EVENT_AT + i * 86_400_000,
      date_only: false,
    })),
  });
  assert.equal(many.occurrences.length, 12);
  assert.equal(eventRule({ offset_mins: -99999 }).offset_mins, -10080);
  assert.equal(eventRule({ offset_mins: 99999 }).offset_mins, 10080);
  assert.equal(priceRule({ offset_mins: -30 }).offset_mins, 0);
});

test("resyncing fresh occurrences keeps fired_events, so nothing repeats", async () => {
  const db = new FakeDb();
  const rule = eventRule({ offset_mins: 0 });
  await handleSync(db, syncPayload([rule]), NOW);
  const row = db.rules.get(rule.id);
  const state = JSON.parse(row.state_json);
  state.fired_events = ["2026-12-23"];
  row.state_json = JSON.stringify(state);

  const moved = eventRule({
    offset_mins: 0,
    occurrences: [
      { id: "2026-12-23", at: EVENT_AT + 3_600_000, date_only: false },
      { id: "2027-02-03", at: EVENT_AT + 42 * 86_400_000, date_only: false },
    ],
  });
  await handleSync(db, syncPayload([moved]), NOW + 60_000);
  const kept = JSON.parse(db.rules.get(rule.id).state_json);
  assert.deepEqual(kept.fired_events, ["2026-12-23"]);
  assert.equal(evaluateRule(moved, kept, null, EVENT_AT + 3_600_000).fire, false);
});

test("cron stays quiet for events while the computer is alive and retries the same body", async () => {
  const db = new FakeDb();
  const rule = eventRule({
    offset_mins: -30,
    created: NOW - 86_400_000,
    occurrences: [{ id: "soon", at: NOW + 10 * 60_000, date_only: false }],
  });
  await handleSync(db, syncPayload([rule]), NOW);
  const sent = [];
  const fetchFn = async (url, options = {}) => {
    if (!String(url).startsWith("https://ntfy.sh/")) throw new Error(`unexpected fetch ${url}`);
    sent.push({ title: options.headers.Title, body: options.body });
    return sent.length === 1 ? new Response("down", { status: 503 }) : new Response("ok");
  };

  let result = await runCron(db, NOW + 60_000, fetchFn);
  assert.equal(result.skipped, "computer-alive");
  assert.equal(sent.length, 0);

  result = await runCron(db, NOW + 4 * 60_000, fetchFn);
  assert.equal(result.fired, 0);
  assert.equal(sent.length, 1);
  assert.equal(db.events.length, 0);

  result = await runCron(db, NOW + 5 * 60_000, fetchFn);
  assert.equal(result.fired, 1);
  assert.equal(sent.length, 2);
  assert.equal(sent[1].title, sent[0].title);
  assert.equal(sent[1].body, sent[0].body);
  assert.equal(db.events.length, 1);
  assert.equal(db.events[0].period, "soon");
});
