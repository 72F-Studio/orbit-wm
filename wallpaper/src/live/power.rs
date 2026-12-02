// SPDX-License-Identifier: MPL-2.0

//! Orbit: whether the computer runs on battery, read from sysfs.

use std::path::Path;
use std::time::{Duration, Instant};

const RECHECK: Duration = Duration::from_secs(10);

#[derive(Debug, Default)]
pub struct Power {
    checked: Option<(Instant, bool)>,
}

impl Power {
    /// `true` when a mains supply exists and none is online. Desktops without
    /// one count as plugged in. Re-read at most every ten seconds.
    pub fn on_battery(&mut self) -> bool {
        if let Some((at, value)) = self.checked
            && at.elapsed() < RECHECK
        {
            return value;
        }
        let value = on_battery_in(Path::new("/sys/class/power_supply"));
        self.checked = Some((Instant::now(), value));
        value
    }
}

fn on_battery_in(root: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(root) else {
        return false;
    };
    let mut mains = false;
    for entry in entries.flatten() {
        let path = entry.path();
        let kind = std::fs::read_to_string(path.join("type")).unwrap_or_default();
        if kind.trim() != "Mains" {
            continue;
        }
        mains = true;
        let online = std::fs::read_to_string(path.join("online")).unwrap_or_default();
        if online.trim() == "1" {
            return false;
        }
    }
    mains
}

#[cfg(test)]
mod tests {
    use super::on_battery_in;
    use std::fs;

    fn supply(root: &std::path::Path, name: &str, kind: &str, online: Option<&str>) {
        let dir = root.join(name);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("type"), format!("{kind}\n")).unwrap();
        if let Some(online) = online {
            fs::write(dir.join("online"), format!("{online}\n")).unwrap();
        }
    }

    #[test]
    fn reads_mains_state() {
        let tmp = tempfile::tempdir().unwrap();
        supply(tmp.path(), "BAT0", "Battery", None);
        supply(tmp.path(), "ACAD", "Mains", Some("0"));
        assert!(on_battery_in(tmp.path()));
        supply(tmp.path(), "ACAD", "Mains", Some("1"));
        assert!(!on_battery_in(tmp.path()));
    }

    #[test]
    fn desktops_without_mains_count_as_plugged_in() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(!on_battery_in(tmp.path()));
        assert!(!on_battery_in(&tmp.path().join("missing")));
    }
}
