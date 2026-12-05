//! Persisted daemon state: whether the lights are wanted on, plus the colours
//! captured before the last lights-out.
//!
//! State is deliberately separate from the config: it is machine-local and
//! rewritten by the daemon, while the config is hand-edited.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::util::now_local;

/// One device that accepted a write.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppliedDevice {
    /// Name reported by the device.
    pub name: String,
    /// Route it was reached on.
    pub route: String,
    /// Colour written, six hex digits.
    pub color: String,
}

/// Everything the daemon remembers across restarts.
///
/// One truth, `lit`: the daemon reconciles the mouse to it at startup, when a
/// device appears, and on every drift check. There is no clock and no second
/// flag that has to agree with it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    /// Whether the lights should be on.
    pub lit: bool,
    /// When the last write happened (RFC 3339, local offset).
    pub updated_at: Option<String>,
    /// What the last write was: `startup`, `manual`, `arrival`, `drift`.
    pub last_action: Option<String>,
    /// Per-route colour that was live before lighting was turned off.
    pub captured: BTreeMap<String, String>,
    /// Devices that accepted the most recent write.
    pub applied: Vec<AppliedDevice>,
}

impl Default for State {
    /// A first run leaves the lights alone.
    fn default() -> Self {
        Self {
            lit: true,
            updated_at: None,
            last_action: None,
            captured: BTreeMap::new(),
            applied: Vec::new(),
        }
    }
}

impl State {
    /// Load state next to the config, falling back to an empty state.
    ///
    /// A corrupt state file must not stop the daemon: losing the captured
    /// colour is recoverable, a daemon that refuses to start is not.
    #[must_use]
    pub fn load(config_path: &Path) -> Self {
        let path = crate::config::state_path(config_path);
        let Ok(text) = std::fs::read_to_string(&path) else {
            return Self::default();
        };
        let Ok(mut value) = serde_json::from_str::<serde_json::Value>(&text) else {
            return Self::default();
        };
        // A state written by the scheduled build has no `lit`; it recorded the
        // phase in `manual` or `phase`. Carry that choice over instead of
        // turning the lights back on during an upgrade.
        if value.get("lit").is_none() {
            let legacy = value
                .get("manual")
                .or_else(|| value.get("phase"))
                .and_then(serde_json::Value::as_str);
            value["lit"] = serde_json::json!(legacy != Some("off"));
        }
        let mut state: Self = serde_json::from_value(value).unwrap_or_default();
        // An entry written by an older build can say `released` where a colour
        // belongs. Drop it rather than parsing it at every use.
        state
            .captured
            .retain(|_, hex| crate::util::parse_hex_color(hex).is_ok());
        state
    }

    /// Write state atomically next to the config.
    pub fn save(&self, config_path: &Path) -> Result<()> {
        let path = crate::config::state_path(config_path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("create {}", parent.display()))?;
        }
        let temporary = path.with_extension("json.tmp");
        let text = serde_json::to_string_pretty(self)?;
        std::fs::write(&temporary, text)
            .with_context(|| format!("write {}", temporary.display()))?;
        std::fs::rename(&temporary, &path)
            .with_context(|| format!("replace {}", path.display()))?;
        Ok(())
    }

    /// Record a completed write.
    pub fn record(&mut self, lit: bool, action: &str, applied: &[AppliedDevice]) {
        self.lit = lit;
        self.last_action = Some(action.to_string());
        self.updated_at = Some(now_local().to_rfc3339());
        self.applied = applied.to_vec();
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::State;

    fn scratch(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("logilight-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        path.join("config.toml")
    }

    #[test]
    fn a_fresh_state_leaves_the_lights_on() {
        let config = scratch("fresh");
        assert!(State::load(&config).lit);
    }

    #[test]
    fn a_state_written_by_the_scheduled_build_keeps_the_lights_off() {
        let config = scratch("legacy-off");
        std::fs::write(
            crate::config::state_path(&config),
            r#"{"phase":"off","manual":"off","manual_until":null}"#,
        )
        .unwrap();
        assert!(!State::load(&config).lit);
    }

    #[test]
    fn a_saved_switch_position_survives_a_reload() {
        let config = scratch("round-trip");
        let mut state = State::default();
        state.record(false, "manual", &[]);
        state.save(&config).unwrap();
        let loaded = State::load(&config);
        assert!(!loaded.lit);
        assert_eq!(loaded.last_action.as_deref(), Some("manual"));
    }
}
