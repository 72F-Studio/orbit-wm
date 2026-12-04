// SPDX-License-Identifier: GPL-3.0-only

//! User-visible failures. Every stage has its own stable code, `ORB-P..`.

use crate::fl;

pub const ISSUES_URL: &str = "https://github.com/72F-Studio/orbit-wm/issues/new";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    pub code: &'static str,
    /// Redacted technical detail, shown under "View more" and in reports.
    pub detail: String,
}

impl Failure {
    pub fn new(code: &'static str, detail: impl std::fmt::Display) -> Self {
        Self {
            code,
            detail: redact(&detail.to_string()),
        }
    }

    /// Headline, what to try, and why it happened.
    pub fn texts(&self) -> (String, String, String) {
        match self.code {
            "ORB-P01" => (fl!("p01-headline"), fl!("p01-description"), fl!("p01-why")),
            "ORB-P02" => (fl!("p02-headline"), fl!("p02-description"), fl!("p02-why")),
            "ORB-P03" => (fl!("p03-headline"), fl!("p03-description"), fl!("p03-why")),
            "ORB-P10" => (fl!("p10-headline"), fl!("p10-description"), fl!("p10-why")),
            "ORB-P11" => (fl!("p11-headline"), fl!("p11-description"), fl!("p11-why")),
            "ORB-P12" => (fl!("p12-headline"), fl!("p12-description"), fl!("p12-why")),
            "ORB-P13" => (fl!("p13-headline"), fl!("p13-description"), fl!("p13-why")),
            "ORB-P14" => (fl!("p14-headline"), fl!("p14-description"), fl!("p14-why")),
            "ORB-P15" => (fl!("p15-headline"), fl!("p15-description"), fl!("p15-why")),
            "ORB-P16" => (fl!("p16-headline"), fl!("p16-description"), fl!("p16-why")),
            "ORB-P18" => (fl!("p18-headline"), fl!("p18-description"), fl!("p18-why")),
            "ORB-P20" => (fl!("p20-headline"), fl!("p20-description"), fl!("p20-why")),
            "ORB-P21" => (fl!("p21-headline"), fl!("p21-description"), fl!("p21-why")),
            "ORB-P22" => (fl!("p22-headline"), fl!("p22-description"), fl!("p22-why")),
            "ORB-P23" => (fl!("p23-headline"), fl!("p23-description"), fl!("p23-why")),
            "ORB-P24" => (fl!("p24-headline"), fl!("p24-description"), fl!("p24-why")),
            "ORB-P25" => (fl!("p25-headline"), fl!("p25-description"), fl!("p25-why")),
            "ORB-P26" => (fl!("p26-headline"), fl!("p26-description"), fl!("p26-why")),
            "ORB-P27" => (fl!("p27-headline"), fl!("p27-description"), fl!("p27-why")),
            "ORB-P28" => (fl!("p28-headline"), fl!("p28-description"), fl!("p28-why")),
            "ORB-P29" => (fl!("p29-headline"), fl!("p29-description"), fl!("p29-why")),
            "ORB-P30" => (fl!("p30-headline"), fl!("p30-description"), fl!("p30-why")),
            "ORB-L01" => (fl!("l01-headline"), fl!("l01-description"), fl!("l01-why")),
            "ORB-L02" => (fl!("l02-headline"), fl!("l02-description"), fl!("l02-why")),
            "ORB-L03" => (fl!("l03-headline"), fl!("l03-description"), fl!("l03-why")),
            "ORB-L04" => (fl!("l04-headline"), fl!("l04-description"), fl!("l04-why")),
            "ORB-L05" => (fl!("l05-headline"), fl!("l05-description"), fl!("l05-why")),
            "ORB-L06" => (fl!("l06-headline"), fl!("l06-description"), fl!("l06-why")),
            "ORB-L07" => (fl!("l07-headline"), fl!("l07-description"), fl!("l07-why")),
            "ORB-L08" => (fl!("l08-headline"), fl!("l08-description"), fl!("l08-why")),
            "ORB-P19" => (fl!("p19-headline"), fl!("p19-description"), fl!("p19-why")),
            _ => (fl!("p17-headline"), fl!("p17-description"), fl!("p17-why")),
        }
    }

    /// A prefilled GitHub issue. The user reads it and submits it themselves.
    pub fn report_url(&self) -> String {
        let title = format!("Orbit Settings problem ({})", self.code);
        let body = format!(
            "Error code: {}\nOrbit Settings: {}\nDetail: {}\n\nWhat were you doing when this happened?\n",
            self.code,
            crate::VERSION,
            self.detail,
        );
        format!(
            "{ISSUES_URL}?title={}&body={}",
            percent_encode(&title),
            percent_encode(&body)
        )
    }
}

/// Keep the home folder (and with it the user name) out of anything shown or
/// reported.
pub fn redact(s: &str) -> String {
    match std::env::var("HOME") {
        Ok(home) if !home.is_empty() => s.replace(&home, "~"),
        _ => s.to_owned(),
    }
}

pub fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_links_are_encoded() {
        let url = Failure {
            code: "ORB-P11",
            detail: "a b&c".into(),
        }
        .report_url();
        assert!(url.starts_with(ISSUES_URL));
        assert!(!url[ISSUES_URL.len()..].contains(' '));
        assert!(url.contains("a%20b%26c"));
    }

    #[test]
    fn every_code_has_its_own_text() {
        crate::localize::localize();
        let codes = [
            "ORB-P01", "ORB-P02", "ORB-P03", "ORB-P10", "ORB-P11", "ORB-P12", "ORB-P13", "ORB-P14",
            "ORB-P15", "ORB-P16", "ORB-P17", "ORB-P18", "ORB-P20", "ORB-P21", "ORB-P22", "ORB-P23",
            "ORB-P19", "ORB-P24", "ORB-P25", "ORB-P26", "ORB-P27", "ORB-P28", "ORB-P29", "ORB-P30",
            "ORB-L01", "ORB-L02", "ORB-L03", "ORB-L04", "ORB-L05", "ORB-L06", "ORB-L07", "ORB-L08",
        ];
        let whys: Vec<_> = codes
            .iter()
            .map(|c| Failure::new(c, "").texts().2)
            .collect();
        for (i, why) in whys.iter().enumerate() {
            assert!(!why.is_empty());
            assert_eq!(whys.iter().filter(|w| *w == why).count(), 1, "{}", codes[i]);
        }
    }
}
