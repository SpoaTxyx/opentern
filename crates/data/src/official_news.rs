//! Headlines from the people who make the news: the Federal Reserve, the
//! ECB and Spain's CNMV (inside information and other relevant facts of
//! listed companies, and its own press notes). Their public RSS feeds, no
//! key. Only the headline, who it's about, the time and the link are kept;
//! the text stays on the publisher's page.
//!
//! The CNMV's company feeds carry one session only, so they're asked for
//! while the app is open and what they said is kept in the local history
//! database.
//!
//! Terms, read 2026-12-29: the Board's site is in the public domain unless
//! marked (cite the Board); the ECB lets its site's information be used
//! freely, citing it; the CNMV allows private use freely.

use crate::history::{History, db_err};
use crate::provider::{self, Error, Result};
use rusqlite::params;

/// The CNMV's feeds ask not to be read more often than this (their `ttl`).
pub const EVERY: std::time::Duration = std::time::Duration::from_secs(15 * 60);
/// Headlines older than this are dropped from the database.
const KEEP_MS: i64 = 2 * 365 * 86_400_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Outlet {
    Fed,
    Ecb,
    Cnmv,
}

impl Outlet {
    pub const ALL: [Outlet; 3] = [Outlet::Fed, Outlet::Ecb, Outlet::Cnmv];

    /// Its id in the sources catalogue and the sync log.
    pub fn id(self) -> &'static str {
        match self {
            Outlet::Fed => "fed-news",
            Outlet::Ecb => "ecb-news",
            Outlet::Cnmv => "cnmv",
        }
    }

    fn from_id(id: &str) -> Option<Outlet> {
        Outlet::ALL.into_iter().find(|o| o.id() == id)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Press,
    Speech,
    Interview,
    /// A listed company's inside information (it can move the price).
    Inside,
    /// A listed company's other relevant information.
    Company,
}

impl Kind {
    const ALL: [Kind; 5] = [Kind::Press, Kind::Speech, Kind::Interview, Kind::Inside, Kind::Company];

    fn key(self) -> &'static str {
        match self {
            Kind::Press => "press",
            Kind::Speech => "speech",
            Kind::Interview => "interview",
            Kind::Inside => "inside",
            Kind::Company => "company",
        }
    }
}

pub struct Feed {
    pub url: &'static str,
    pub outlet: Outlet,
    pub kind: Kind,
}

pub const FEEDS: [Feed; 6] = [
    Feed {
        url: "https://www.federalreserve.gov/feeds/press_all.xml",
        outlet: Outlet::Fed,
        kind: Kind::Press,
    },
    Feed {
        url: "https://www.federalreserve.gov/feeds/speeches.xml",
        outlet: Outlet::Fed,
        kind: Kind::Speech,
    },
    Feed {
        url: "https://www.ecb.europa.eu/rss/press.html",
        outlet: Outlet::Ecb,
        kind: Kind::Press,
    },
    Feed {
        url: "https://www.cnmv.es/portal/informacion-privilegiada/RSS.asmx/GetNoticiasCNMV",
        outlet: Outlet::Cnmv,
        kind: Kind::Inside,
    },
    Feed {
        url: "https://www.cnmv.es/portal/Otra-Informacion-Relevante/RSS.asmx/GetNoticiasCNMV",
        outlet: Outlet::Cnmv,
        kind: Kind::Company,
    },
    Feed {
        url: "https://www.cnmv.es/portal/RSS/RSS.asmx/GetDatos?iID=1",
        outlet: Outlet::Cnmv,
        kind: Kind::Press,
    },
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// What makes it the same item next time (the feed's `guid`).
    pub key: String,
    pub outlet: Outlet,
    pub kind: Kind,
    /// The company it's about; empty when it isn't about one.
    pub who: String,
    pub title: String,
    /// The publisher's own heading for it ("Pago de dividendos"); may be
    /// empty.
    pub topic: String,
    pub link: String,
    /// Unix ms.
    pub time: i64,
}

impl Item {
    /// The daily buyback notices, most of what companies file: worth
    /// keeping, not worth a place among a few top headlines.
    pub fn routine(&self) -> bool {
        self.topic.starts_with("Programas de recompra")
    }
}

/// `&amp;`, `&#8217;`, `&#x2019;`… to characters, in one pass, so an
/// escaped escape stays as written.
pub(crate) fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest.char_indices().take(12).find(|(_, c)| *c == ';').map(|(i, _)| i);
        let c = end.and_then(|e| match &rest[1..e] {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            n => {
                let n = n.strip_prefix('#')?;
                match n.strip_prefix(['x', 'X']) {
                    Some(h) => u32::from_str_radix(h, 16).ok(),
                    None => n.parse().ok(),
                }
                .and_then(char::from_u32)
            }
        });
        match (c, end) {
            (Some(c), Some(e)) => {
                out.push(c);
                rest = &rest[e + 1..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// One line of text: runs of spaces and line breaks become one space.
fn tidy(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The text of `<name …>…</name>`, whatever its case (the CNMV writes
/// `<Title>`).
fn tag(item: &str, name: &str) -> Option<String> {
    let low = item.to_ascii_lowercase();
    let start = low
        .match_indices(&format!("<{name}"))
        .map(|(i, m)| i + m.len())
        .find(|&i| low[i..].starts_with(['>', ' ']))?;
    let a = start + low[start..].find('>')? + 1;
    let b = a + low[a..].find(&format!("</{name}>"))?;
    let raw = item[a..b].trim();
    Some(
        match raw.strip_prefix("<![CDATA[").and_then(|x| x.strip_suffix("]]>")) {
            Some(plain) => plain.trim().to_string(),
            None => unescape(raw),
        },
    )
}

/// The CNMV's description: `<p><b>18:51  28/12/2026  </b> Topic<BR/><BR/>
/// What it says</p>`, as (topic, what it says).
fn cnmv_parts(html: &str) -> (String, String) {
    let body = html.split_once("</b>").map_or(html, |(_, b)| b);
    let mut parts = Vec::new();
    for part in body.replace("<br/>", "<BR/>").split("<BR/>") {
        let mut text = String::new();
        let mut inside = false;
        for c in part.chars() {
            match c {
                '<' => inside = true,
                '>' if inside => inside = false,
                c if !inside => text.push(c),
                _ => {}
            }
        }
        let text = tidy(&unescape(&text));
        if !text.is_empty() {
            parts.push(text);
        }
    }
    if parts.is_empty() {
        return Default::default();
    }
    let topic = parts.remove(0);
    (topic, parts.join(" "))
}

/// Only web addresses are ever opened, and only over https.
fn web_link(s: &str) -> Option<String> {
    let rest = s.trim().strip_prefix("https://")?;
    // The ECB writes "https://www.ecb.europa.eu//press/…".
    Some(format!("https://{}", rest.replacen("//", "/", 1)))
}

/// The ECB's feed mixes what it publishes; the address says which it is.
fn kind_of(feed: &Feed, link: &str) -> Kind {
    match feed.outlet {
        Outlet::Ecb if link.contains("/press/key/") => Kind::Speech,
        Outlet::Ecb if link.contains("/press/inter/") => Kind::Interview,
        _ => feed.kind,
    }
}

/// Reads one feed. `None` when it isn't a feed at all (an error page); a
/// feed with nothing in it is an empty list.
pub fn parse(xml: &str, feed: &Feed) -> Option<Vec<Item>> {
    if !xml.contains("<rss") {
        return None;
    }
    let items = xml.split("<item>").skip(1).filter_map(|raw| {
        let raw = raw.split("</item>").next()?;
        let title = tidy(&tag(raw, "title")?);
        let link = web_link(&tag(raw, "link")?)?;
        let time = tag(raw, "pubdate")
            .and_then(|d| jiff::fmt::rfc2822::parse(&d).ok())?
            .timestamp()
            .as_millisecond();
        let key = tag(raw, "guid")
            .filter(|g| !g.is_empty())
            .unwrap_or_else(|| link.clone());
        let mut item = Item {
            key,
            outlet: feed.outlet,
            kind: kind_of(feed, &link),
            who: String::new(),
            title,
            topic: String::new(),
            link,
            time,
        };
        if matches!(feed.kind, Kind::Inside | Kind::Company) {
            let (topic, what) = cnmv_parts(&tag(raw, "description").unwrap_or_default());
            item.who = std::mem::take(&mut item.title);
            item.title = if what.is_empty() { topic.clone() } else { what };
            item.topic = topic;
        }
        (!item.title.is_empty()).then_some(item)
    });
    Some(items.collect())
}

pub fn fetch(feed: &Feed) -> Result<Vec<Item>> {
    let xml = provider::get_text(&provider::agent(), feed.url)?;
    parse(&xml, feed).ok_or_else(|| Error::Bad("The reply isn't a news feed.".into()))
}

impl History {
    fn news_table(&self) -> Result<()> {
        self.conn()
            .execute_batch(
                "CREATE TABLE IF NOT EXISTS official_news (
                    outlet TEXT NOT NULL,
                    key TEXT NOT NULL,
                    kind TEXT NOT NULL,
                    who TEXT NOT NULL,
                    title TEXT NOT NULL,
                    topic TEXT NOT NULL,
                    link TEXT NOT NULL,
                    time INTEGER NOT NULL,
                    PRIMARY KEY (outlet, key)
                ) WITHOUT ROWID;
                CREATE INDEX IF NOT EXISTS official_news_time ON official_news (time);",
            )
            .map_err(db_err)
    }

    /// Keeps headlines; one already there is updated (publishers correct
    /// them). Returns how many were new.
    pub fn store_news(&mut self, items: &[Item], now: i64) -> Result<usize> {
        self.news_table()?;
        let tx = self.conn_mut().transaction().map_err(db_err)?;
        let count = |tx: &rusqlite::Transaction| -> Result<i64> {
            tx.query_row("SELECT COUNT(*) FROM official_news", [], |r| r.get(0))
                .map_err(db_err)
        };
        let before = count(&tx)?;
        for i in items {
            tx.execute(
                "INSERT INTO official_news (outlet, key, kind, who, title, topic, link, time)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT(outlet, key) DO UPDATE SET kind=?3, who=?4, title=?5, topic=?6, link=?7, time=?8",
                params![
                    i.outlet.id(),
                    i.key,
                    i.kind.key(),
                    i.who,
                    i.title,
                    i.topic,
                    i.link,
                    i.time
                ],
            )
            .map_err(db_err)?;
        }
        let new = count(&tx)? - before;
        tx.execute("DELETE FROM official_news WHERE time < ?1", params![now - KEEP_MS])
            .map_err(db_err)?;
        tx.commit().map_err(db_err)?;
        Ok(new.max(0) as usize)
    }

    /// The newest headlines first.
    pub fn news(&self, limit: usize) -> Vec<Item> {
        let read = || -> rusqlite::Result<Vec<Item>> {
            let mut q = self.conn().prepare(
                "SELECT outlet, key, kind, who, title, topic, link, time FROM official_news
                 ORDER BY time DESC, key DESC LIMIT ?1",
            )?;
            let rows = q.query_map(params![limit as i64], |r| {
                let outlet = Outlet::from_id(&r.get::<_, String>(0)?);
                let kind = r.get::<_, String>(2)?;
                let kind = Kind::ALL.into_iter().find(|k| k.key() == kind);
                let (Some(outlet), Some(kind)) = (outlet, kind) else {
                    return Ok(None);
                };
                Ok(Some(Item {
                    outlet,
                    key: r.get(1)?,
                    kind,
                    who: r.get(3)?,
                    title: r.get(4)?,
                    topic: r.get(5)?,
                    link: r.get(6)?,
                    time: r.get(7)?,
                }))
            })?;
            Ok(rows.filter_map(|r| r.ok().flatten()).collect())
        };
        // No table yet: nothing has been read.
        read().unwrap_or_default()
    }
}

/// Asks every feed once and keeps what they say. A publisher that fails
/// doesn't stop the others; each one's result goes in the sync log.
pub fn update() -> Result<usize> {
    let mut new = 0;
    for outlet in Outlet::ALL {
        let mut error = None;
        let mut items = Vec::new();
        for f in FEEDS.iter().filter(|f| f.outlet == outlet) {
            match fetch(f) {
                Ok(v) => items.extend(v),
                Err(e) => error = Some(e.to_string()),
            }
        }
        // Opened after the requests, so no other sync waits for them.
        let mut h = History::open()?;
        new += h.store_news(&items, provider::now_ms())?;
        h.record_sync(outlet.id(), error.is_none(), error.as_deref());
    }
    Ok(new)
}

/// Keeps the headlines current for as long as the app runs: now, and then
/// every `EVERY`. Calling it again does nothing.
pub fn keep_updated() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let _ = std::thread::Builder::new().name("news-update".into()).spawn(|| {
            loop {
                let _ = update();
                std::thread::sleep(EVERY);
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    // Shapes as the three publishers send them; the companies are made up.
    const CNMV: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<rss version="2.0"><Channel><title>CNMV - Otra informacion relevante.</title>
<item>
  <Title>EJEMPLO &amp; HIJOS, S.A.</Title>
  <link><![CDATA[https://www.cnmv.es/Portal/Otra-Informacion-Relevante/Resultado-OIR.aspx?nreg=1]]></link>
  <guid isPermaLink="true"><![CDATA[https://www.cnmv.es/Portal/Otra-Informacion-Relevante/Resultado-OIR.aspx?nreg=1]]></guid>
  <pubDate>Mon, 28 Dec 2026 16:50:57 GMT</pubDate>
  <description><![CDATA[<p><b>17:50  28/12/2026  </b> Otra información relevante<BR/><BR/>Pago de dividendo a cuenta</p>]]></description>
</item>
<item>
  <Title>OTRA, S.A.</Title>
  <link>https://www.cnmv.es/x?nreg=2</link>
  <pubDate>Mon, 28 Dec 2026 17:00:00 GMT</pubDate>
  <description><![CDATA[<p><b>18:00  28/12/2026  </b> Programas de recompra de acciones, estabilización y autocartera</p>]]></description>
</item>
</Channel></rss>"#;

    const ECB: &str = r#"<rss version="2.0"><channel><title>ECB</title><item><title> A &#8220;digital&#8221; euro</title><link>https://www.ecb.europa.eu//press/a.en.html</link><guid>g1</guid><pubDate>Thu, 24 Dec 2026 08:00:00 +0100</pubDate></item><item><title>Bad link</title><link>javascript:alert(1)</link><pubDate>Thu, 24 Dec 2026 08:00:00 +0100</pubDate></item></channel></rss>"#;

    fn feed(outlet: Outlet, kind: Kind) -> &'static Feed {
        FEEDS.iter().find(|f| f.outlet == outlet && f.kind == kind).unwrap()
    }

    #[test]
    fn cnmv_items_name_the_company_and_what_it_said() {
        let v = parse(CNMV, feed(Outlet::Cnmv, Kind::Company)).unwrap();
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].who, "EJEMPLO & HIJOS, S.A.");
        assert_eq!(v[0].title, "Pago de dividendo a cuenta");
        assert_eq!(v[0].topic, "Otra información relevante");
        assert_eq!(v[0].time, 1_798_476_657_000);
        assert!(!v[0].routine());
        // No text of its own: the topic is the headline, the link its key.
        assert!(v[1].routine());
        assert_eq!(v[1].title, v[1].topic);
        assert_eq!(v[1].key, v[1].link);
    }

    #[test]
    fn titles_and_links_are_cleaned() {
        let v = parse(ECB, feed(Outlet::Ecb, Kind::Press)).unwrap();
        // The one without a web address is left out.
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].title, "A \u{201c}digital\u{201d} euro");
        assert_eq!(v[0].link, "https://www.ecb.europa.eu/press/a.en.html");
        let ecb = feed(Outlet::Ecb, Kind::Press);
        assert_eq!(
            kind_of(ecb, "https://www.ecb.europa.eu/press/inter/date/x"),
            Kind::Interview
        );
        assert_eq!(kind_of(ecb, "https://www.ecb.europa.eu/press/pr/date/x"), Kind::Press);
        assert_eq!(
            unescape("a &amp;lt; b & c &#x2019; &bogus; &#99999999;"),
            "a &lt; b & c \u{2019} &bogus; &#99999999;"
        );
    }

    #[test]
    fn an_empty_feed_is_not_an_error_page() {
        let f = feed(Outlet::Cnmv, Kind::Inside);
        assert_eq!(parse("<rss version=\"2.0\"><Channel></Channel></rss>", f), Some(vec![]));
        assert_eq!(parse("<html>Sorry</html>", f), None);
    }

    #[test]
    fn headlines_are_kept_once_newest_first() {
        let dir = std::env::temp_dir().join(format!("opendesk-news-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut h = History::open_at(&dir.join("history.db")).unwrap();
        assert!(h.news(10).is_empty());
        let now = 1_798_500_000_000;
        let mut v = parse(CNMV, feed(Outlet::Cnmv, Kind::Company)).unwrap();
        v.extend(parse(ECB, feed(Outlet::Ecb, Kind::Press)).unwrap());
        assert_eq!(h.store_news(&v, now).unwrap(), 3);
        // Again, with one corrected and one too old to keep.
        v[0].title = "Corregido".into();
        let old = Item {
            key: "old".into(),
            time: now - KEEP_MS - 1,
            ..v[0].clone()
        };
        v.push(old);
        h.store_news(&v, now).unwrap();
        let got = h.news(10);
        assert_eq!(got.len(), 3);
        assert_eq!(got[0].who, "OTRA, S.A.");
        assert_eq!(got[1].title, "Corregido");
        assert_eq!(got[2].outlet, Outlet::Ecb);
        assert_eq!(h.news(1).len(), 1);
        drop(h);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
