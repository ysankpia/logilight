//! The foreground daemon.
//!
//! One loop owns everything: it reconciles the mouse to the switch position at
//! startup, when a device appears, and on a fixed interval, because the colour
//! is held in the device's RAM and a sleep can forget it. The HID access stays
//! in this one process, because macOS grants Input Monitoring per code-signing
//! identity and per process.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::Result;
use clap::Args;

use crate::config::{Config, OFF_COLOR};
use crate::device::{self, FoundDevice};
use crate::state::{AppliedDevice, State};
use crate::util::{Rgb, format_hex_color, now_local, parse_hex_color};

/// Arguments for `logilight daemon`.
#[derive(Debug, Args)]
pub struct DaemonArgs {
    /// Apply the current switch position once and exit.
    #[arg(long)]
    pub once: bool,
}

/// Run the daemon until terminated.
pub fn run(config: Config, config_path: PathBuf, args: DaemonArgs) -> Result<()> {
    let runtime = crate::util::runtime()?;
    runtime.block_on(async move {
        if args.once {
            return Scheduler::new(config, config_path).tick("startup").await;
        }
        let lit = State::load(&config_path).lit;
        log(
            &config,
            &format!(
                "started — lights {}, check every {}s",
                on_off(lit),
                config.reapply.interval_seconds
            ),
        );
        if !openlogi_hid::permissions::has_access() {
            log(
                &config,
                "Input Monitoring is not granted to this process — device writes will fail",
            );
        }
        match device::lighting_devices(&config, false).await {
            Ok(devices) if devices.is_empty() => {
                log(
                    &config,
                    "no lighting-capable device found yet — will keep scanning",
                );
            }
            Ok(devices) => log(
                &config,
                &format!(
                    "devices: {}",
                    devices
                        .iter()
                        .map(|device| format!("{} [{}]", device.name, device.route))
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            ),
            Err(error) => log(&config, &format!("initial enumeration failed: {error:#}")),
        }
        let control_path = config_path.clone();
        let scheduler = Scheduler::new(config, config_path);
        let shared = std::sync::Arc::new(tokio::sync::Mutex::new(scheduler));
        let control = shared.clone();
        tokio::spawn(async move {
            crate::control::serve(control, control_path).await;
        });
        let mut first = true;
        loop {
            let wait = {
                let mut scheduler = shared.lock().await;
                // The first tick is the startup one: it applies the switch
                // position even when the recorded state says it already did.
                let action = if first { "startup" } else { "tick" };
                first = false;
                let outcome = scheduler.tick(action).await;
                let failed = outcome.is_err();
                if let Err(error) = outcome {
                    log(&scheduler.config, &format!("tick failed: {error:#}"));
                }
                if failed {
                    RETRY_AFTER_FAILURE
                } else {
                    interval(&scheduler.config)
                }
            };
            tokio::time::sleep(wait).await;
        }
    })
}

/// How often the loop reconciles the mouse with the switch.
fn interval(config: &Config) -> Duration {
    Duration::from_secs(config.reapply.interval_seconds.max(1))
}

/// How long to sleep after a tick that could not reach the device.
///
/// The write itself already retried, so this only separates evaluations: a
/// failed write must not wait a whole interval before its next attempt.
const RETRY_AFTER_FAILURE: Duration = Duration::from_secs(2);

/// Long-lived state that does not belong in the on-disk state file.
pub(crate) struct Scheduler {
    pub(crate) config: Config,
    config_path: PathBuf,
    /// Routes present at the previous scan, for arrival detection.
    known_routes: BTreeSet<String>,
}

impl Scheduler {
    fn new(config: Config, config_path: PathBuf) -> Self {
        Self {
            config,
            config_path,
            known_routes: BTreeSet::new(),
        }
    }

    /// One reconciliation with the switch position.
    async fn tick(&mut self, action: &str) -> Result<()> {
        let mut state = State::load(&self.config_path);
        let lit = state.lit;
        let devices = match device::lighting_devices(&self.config, false).await {
            Ok(devices) => devices,
            Err(error) => {
                log(&self.config, &format!("enumeration failed: {error:#}"));
                Vec::new()
            }
        };

        let routes: BTreeSet<String> = devices.iter().map(FoundDevice::key).collect();
        let arrived: Vec<String> = routes.difference(&self.known_routes).cloned().collect();
        self.known_routes = routes;

        if devices.is_empty() {
            return Ok(());
        }

        // A device that just appeared may have lost its RAM colour while it was
        // away, and one that cannot report its colour would be skipped by the
        // drift check. Write the switch position to every device instead.
        let refresh_all = action == "startup" || !arrived.is_empty();
        let applied = if refresh_all {
            device::apply_lit(&self.config, &mut state, lit).await?
        } else {
            self.heal(lit, &mut state).await?
        };

        if applied.is_empty() && !refresh_all {
            return Ok(());
        }
        let action = if action == "startup" {
            "startup"
        } else if arrived.is_empty() {
            "drift"
        } else {
            "arrival"
        };
        if refresh_all {
            log(
                &self.config,
                &format!(
                    "lights {} — {} device(s): {}",
                    on_off(lit),
                    applied.len(),
                    describe(&applied)
                ),
            );
        } else if !applied.is_empty() {
            log(
                &self.config,
                &format!(
                    "re-applied {} on {} device(s): {}",
                    on_off(lit),
                    applied.len(),
                    describe(&applied)
                ),
            );
        }
        state.record(lit, action, &applied);
        state.save(&self.config_path)?;
        Ok(())
    }

    /// Rewrite the wanted colour only where the device shows something else.
    ///
    /// An unreadable device is skipped rather than written blindly: a device
    /// that answers HID++ but not the colour read is not necessarily wrong,
    /// and hammering it on every tick would be worse than a stale LED.
    async fn heal(&self, lit: bool, state: &mut State) -> Result<Vec<AppliedDevice>> {
        let devices = device::lighting_devices(&self.config, false).await?;
        let mut applied = Vec::new();
        for device in &devices {
            let wanted = if lit {
                wanted_on_color(&self.config, state, device)
            } else {
                OFF_COLOR
            };
            let differs = matches!(
                device::read_color(&device.route).await,
                Ok(Some(current)) if current != wanted
            );
            if !differs {
                continue;
            }
            match device::write_color(&device.route, wanted).await {
                Ok(()) => applied.push(AppliedDevice {
                    name: device.name.clone(),
                    route: device.route.to_string(),
                    color: format_hex_color(wanted),
                }),
                Err(error) => log(
                    &self.config,
                    &format!("re-apply failed on {}: {error}", device.name),
                ),
            }
        }
        Ok(applied)
    }
}

/// The colour the "on" position should show for one device.
fn wanted_on_color(config: &Config, state: &State, device: &FoundDevice) -> Rgb {
    let fallback = parse_hex_color(&config.restore.fallback).unwrap_or(Rgb::new(255, 255, 255));
    state
        .captured
        .get(&device.key())
        .and_then(|hex| parse_hex_color(hex).ok())
        .unwrap_or(fallback)
}

fn on_off(lit: bool) -> &'static str {
    if lit { "on" } else { "off" }
}

fn describe(applied: &[AppliedDevice]) -> String {
    applied
        .iter()
        .map(|entry| {
            if entry.color == device::RELEASED {
                format!("{} → released", entry.name)
            } else {
                format!("{} → #{}", entry.name, entry.color)
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Write a timestamped line when the config asks for it.
pub(crate) fn log(config: &Config, message: &str) {
    if config.verbose {
        println!("{} {message}", now_local().format("%Y-%m-%d %H:%M:%S"));
    }
}
