// SPDX-License-Identifier: GPL-3.0-only

//! Bluetooth audio sink toggle via WirePlumber's `bluez5.roles` drop-in.
//!
//! By default Orbit disables `a2dp_sink`, `hfp_hf`, and `hsp_hs` so a paired
//! phone doesn't hijack the PC's speakers when it connects. Headphones and
//! speakers (`a2dp_source`, `hfp_ag`, `hsp_ag`) keep working either way.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

const CONF_NAME: &str = "52-orbit-bluetooth-audio.conf";

const CONF_OFF: &str = "\
# Managed by Orbit Settings: keep phone/external audio from routing into this
# PC by default. Headphones and speakers still work (a2dp_source, hfp_ag,
# hsp_ag); receiving audio from a phone (a2dp_sink, hfp_hf, hsp_hs) is off.
monitor.bluez.properties = {
  bluez5.roles = [ a2dp_source hfp_ag hsp_ag ]
}
";

const CONF_ON: &str = "\
# Managed by Orbit Settings: allow receiving Bluetooth audio from phones and
# other external devices (A2DP sink and HFP/HSP hands-free roles enabled).
monitor.bluez.properties = {
  bluez5.roles = [ a2dp_sink a2dp_source bap_sink bap_source hsp_hs hsp_ag hfp_hf hfp_ag ]
}
";

pub fn config_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(
        base.join("wireplumber")
            .join("wireplumber.conf.d")
            .join(CONF_NAME),
    )
}

pub fn is_audio_sink_enabled() -> bool {
    let Some(path) = config_path() else {
        return false;
    };
    let Ok(contents) = fs::read_to_string(path) else {
        return false;
    };
    is_audio_sink_enabled_in(&contents)
}

fn is_audio_sink_enabled_in(contents: &str) -> bool {
    contents.lines().any(|line| {
        let trimmed = line.split('#').next().unwrap_or("");
        trimmed
            .split(|c: char| c.is_whitespace() || matches!(c, '[' | ']' | '=' | ','))
            .any(|tok| tok == "a2dp_sink")
    })
}

pub fn set_audio_sink_enabled(enabled: bool) -> Result<(), String> {
    let path = config_path().ok_or_else(|| "HOME/XDG_CONFIG_HOME is not set".to_string())?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    let body = if enabled { CONF_ON } else { CONF_OFF };
    fs::write(&path, body).map_err(|e| format!("{}: {e}", path.display()))?;

    let output = Command::new("systemctl")
        .args(["--user", "restart", "wireplumber"])
        .output()
        .map_err(|e| format!("systemctl --user restart wireplumber: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "systemctl --user restart wireplumber exited with {}: {}",
            output.status,
            stderr.trim()
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_sink_enabled_and_disabled() {
        assert!(!is_audio_sink_enabled_in(CONF_OFF));
        assert!(is_audio_sink_enabled_in(CONF_ON));
        assert!(!is_audio_sink_enabled_in(
            "# a2dp_sink\nbluez5.roles = [ a2dp_source ]"
        ));
    }
}
