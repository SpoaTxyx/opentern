//! Requests to SEC EDGAR: the official US filings, no key and no
//! aggregator. What's read from them is in `company`.
//!
//! EDGAR's fair-access rules: at most 10 requests a second (`limits`
//! spaces them) and a User-Agent that says who is asking, with a contact.
//! The app names itself and its public repository. The SEC may still
//! refuse that and want an email: the user can give one of theirs in the
//! company page. It is kept on this computer and sent only to sec.gov.
//!
//! Privacy: the SEC receives the user's IP, the company asked for and
//! that contact, if given. Nothing else leaves the computer.

use crate::provider::{self, Error, Result, Shared};

const APP: &str = concat!("OpenDesk Terminal/", env!("CARGO_PKG_VERSION"));

/// What the app says when the SEC won't answer without a contact.
pub const REFUSED: &str = "The SEC asks for a contact email before it answers.";

static CONTACT: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// The contact the person saved, for the requests made away from the
/// company page (the source check).
pub fn set_contact(c: Option<String>) {
    *CONTACT.lock().unwrap_or_else(|e| e.into_inner()) = c;
}

pub fn contact() -> Option<String> {
    CONTACT.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// How the app introduces itself.
fn agent(contact: Option<&str>) -> String {
    match contact.map(str::trim).filter(|c| valid_contact(c)) {
        Some(c) => format!("{APP} {c}"),
        None => format!("{APP} (+https://github.com/SpoaTxyx/opentern)"),
    }
}

/// Whether it looks like an email that can go in a header.
pub fn valid_contact(s: &str) -> bool {
    let s = s.trim();
    s.is_ascii()
        && !s.contains(|c: char| c.is_whitespace() || c.is_control())
        && s.split_once('@')
            .is_some_and(|(a, b)| !a.is_empty() && !b.contains('@') && b.contains('.') && !b.ends_with('.'))
}

pub(crate) fn get(url: &str, contact: Option<&str>) -> Result<serde_json::Value> {
    provider::get_json_with(&Shared, url, &[("User-Agent", &agent(contact))]).map_err(|e| match e {
        // There is no key here to refuse.
        Error::Bad(m) if m == provider::KEY_REFUSED => Error::Bad(REFUSED.into()),
        e => e,
    })
}

/// A whole file. `None` when the SEC no longer has it.
pub(crate) fn get_bytes(url: &str) -> Result<Option<Vec<u8>>> {
    let agent = agent(contact().as_deref());
    provider::get_bytes_with(&Shared, url, &[("User-Agent", &agent)]).map_err(|e| match e {
        Error::Bad(m) if m.ends_with("(403).") => Error::Bad(REFUSED.into()),
        e => e,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_email_goes_in_the_header() {
        assert!(valid_contact(" someone@example.com "));
        for bad in [
            "",
            "someone",
            "a@b",
            "a b@example.com",
            "a@b.com\r\nX: 1",
            "@example.com",
            "a@example.",
        ] {
            assert!(!valid_contact(bad), "{bad:?}");
        }
        assert!(agent(Some("someone@example.com")).ends_with(" someone@example.com"));
        assert!(agent(Some("nonsense")).contains("github.com"));
        assert_eq!(agent(None), agent(Some("")));
    }
}
