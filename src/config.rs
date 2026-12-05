//! Configuration file handling.
//!
//! The file is plain TOML so it can be edited by hand and kept in a dotfiles
//! repository. Unknown keys inside a table are rejected, so a typo in a device
//! filter is an error rather than a silently ignored rule.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::util::Rgb;

/// The colour written when lighting is "off".
pub const OFF_COLOR: Rgb = Rgb::new(0, 0, 0);

/// Which devices the switch drives.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DeviceFilter {
    /// Only drive devices whose name contains one of these strings
    /// (case-insensitive). Empty means every lighting-capable HID++ device.
    pub names: Vec<String>,
    /// Only drive devices with this USB/HID vendor id.
    pub vendor_id: Option<u16>,
    /// Only drive devices with one of these USB/HID product ids.
    pub product_ids: Vec<u16>,
}

impl DeviceFilter {
    /// Whether a discovered device passes the filter.
    pub fn matches(&self, vendor_id: u16, product_id: u16, name: &str) -> bool {
        if let Some(wanted) = self.vendor_id
            && vendor_id != wanted
        {
            return false;
        }
        if !self.product_ids.is_empty() && !self.product_ids.contains(&product_id) {
            return false;
        }
        if !self.names.is_empty() {
            let lowered = name.to_lowercase();
            if !self
                .names
                .iter()
                .any(|needle| lowered.contains(&needle.to_lowercase()))
            {
                return false;
            }
        }
        true
    }
}

/// How the daemon keeps the mouse in sync with the switch.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Reapply {
    /// Re-check this often, in seconds. The written colour lives in the
    /// device's RAM, so a sleep or a firmware replay can forget it.
    pub interval_seconds: u64,
    /// Re-apply the current state when a device appears (for example after a
    /// mouse wakes from sleep and the firmware forgot its RAM-only colour).
    pub on_arrival: bool,
}

impl Default for Reapply {
    fn default() -> Self {
        Self {
            interval_seconds: 20,
            on_arrival: true,
        }
    }
}

/// The colour restored when the off window ends.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Restore {
    /// Colour written at dawn, only for a device that cannot take its LEDs
    /// back from the firmware. Six hex digits.
    pub fallback: String,
}

impl Default for Restore {
    fn default() -> Self {
        Self {
            fallback: "ffffff".to_string(),
        }
    }
}

/// Everything the daemon reads from disk.
///
/// Unknown top-level tables are ignored on purpose: a config written by the
/// scheduled build still carries `[schedule]`, and an upgrade must not need a
/// hand edit.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Which devices to drive.
    pub devices: DeviceFilter,
    /// How often to reconcile, and when a device appears.
    pub reapply: Reapply,
    /// What to restore when the lights come back.
    pub restore: Restore,
    /// Write a line per transition to the log.
    pub verbose: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            devices: DeviceFilter::default(),
            reapply: Reapply::default(),
            restore: Restore::default(),
            verbose: true,
        }
    }
}

impl Config {
    /// Load the config, creating the default file when it does not exist.
    pub fn load_or_default(path: &Path) -> Result<Self> {
        if !path.exists() {
            let config = Self::default();
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)
                    .with_context(|| format!("create {}", parent.display()))?;
            }
            std::fs::write(path, config.to_toml()?)
                .with_context(|| format!("write {}", path.display()))?;
            return Ok(config);
        }
        let text =
            std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
        let config: Self =
            toml::from_str(&text).with_context(|| format!("parse {}", path.display()))?;
        config.validate()?;
        Ok(config)
    }

    /// Serialize back to TOML with the documenting comments intact.
    pub fn to_toml(&self) -> Result<String> {
        let mut out = String::new();
        out.push_str("# logilight — a lighting switch for Logitech mice.\n");
        out.push_str("# Edit and restart the agent: launchctl kickstart -k gui/$(id -u)/com.luhui.logilight\n\n");
        out.push_str("# Write a timestamped line per transition to the log.\n");
        out.push_str(&format!("verbose = {}\n\n", self.verbose));
        out.push_str("[devices]\n");
        out.push_str("# Case-insensitive substrings; empty means every lighting-capable device.\n");
        out.push_str(&format!("names = {}\n", toml_array(&self.devices.names)));
        match self.devices.vendor_id {
            Some(id) => out.push_str(&format!("vendor_id = {id}\n")),
            None => out.push_str("# vendor_id = 1133   # 0x046d\n"),
        }
        out.push_str(&format!(
            "product_ids = {}\n\n",
            toml_u16_array(&self.devices.product_ids)
        ));
        out.push_str("[reapply]\n");
        out.push_str("# The colour lives in the device's RAM; a sleep can forget it.\n");
        out.push_str(&format!(
            "interval_seconds = {}\n",
            self.reapply.interval_seconds
        ));
        out.push_str(&format!("on_arrival = {}\n\n", self.reapply.on_arrival));
        out.push_str("[restore]\n");
        out.push_str(&format!(
            "# Colour used only when a device cannot take its LEDs back.\nfallback = \"{}\"\n",
            self.restore.fallback
        ));
        Ok(out)
    }

    /// Reject values that would make the daemon behave unexpectedly.
    pub fn validate(&self) -> Result<()> {
        crate::util::parse_hex_color(&self.restore.fallback)
            .with_context(|| "restore.fallback must be six hex digits")?;
        if self.reapply.interval_seconds == 0 {
            anyhow::bail!("reapply.interval_seconds must be at least 1");
        }
        Ok(())
    }
}

fn toml_array(values: &[String]) -> String {
    let quoted: Vec<String> = values
        .iter()
        .map(|value| format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\"")))
        .collect();
    format!("[{}]", quoted.join(", "))
}

fn toml_u16_array(values: &[u16]) -> String {
    let rendered: Vec<String> = values.iter().map(u16::to_string).collect();
    format!("[{}]", rendered.join(", "))
}

/// `~/Library/Application Support/logilight/config.toml`.
pub fn default_config_path() -> PathBuf {
    data_dir().join("config.toml")
}

/// `~/Library/Application Support/logilight`.
pub fn data_dir() -> PathBuf {
    let home = std::env::var_os("HOME").map_or_else(PathBuf::new, PathBuf::from);
    home.join("Library")
        .join("Application Support")
        .join("logilight")
}

/// State file written next to the config.
pub fn state_path(config_path: &Path) -> PathBuf {
    config_path
        .parent()
        .map_or_else(data_dir, Path::to_path_buf)
        .join("state.json")
}
