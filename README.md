# LogiLight

[![CI](https://github.com/ysankpia/logilight/actions/workflows/ci.yml/badge.svg)](https://github.com/ysankpia/logilight/releases)
[![License](https://img.shields.io/github/license/ysankpia/logilight?color=blue)](LICENSE)

A lighting switch for a Logitech mouse on macOS, without Logi Options+ or G HUB
running in the background.

Turn the lights off and they stay off. No clock, no schedule, nothing turns them
back on by itself. Turn them on and the mouse's own effect returns.

Everything else about the device, including DPI, buttons and effects, belongs to
Logitech G HUB. This tool owns one thing: a switch that survives restarts.

Built on the HID++ device layer from [OpenLogi](https://github.com/AprilNEA/OpenLogi)
(`openlogi-hid`, pinned to `ad3802aa` / v0.8.14). Tested on a **G102 LIGHTSYNC**
(`046d:c092`), which has no `0x8070` colour read-back, and a **G502 HERO**
(`046d:c08b`), which has one.

## What it does

- Writes black through HID++ `0x8070` and the `0x8071` / `0x808x` fallbacks.
- Keeps the switch position in `state.json`. A restart, a login, or a lost
  permission cannot flip it back.
- Hands the LEDs back to the device's firmware when you switch the lights on, so
  the effect you configured in G HUB returns. Only a device that cannot release
  its LEDs is repainted, with the colour captured at lights-out.
- Re-applies the switch position when the mouse appears and on a fixed interval,
  because the written colour lives in the device's RAM and a sleep can forget
  it. Devices that cannot report their colour are never rewritten blindly.
- Runs as a per-user `launchd` agent. It asks for **Input Monitoring** and
  nothing else. No input tap, no network.

## Install

Requirements: macOS 13+, Rust stable, and the mouse connected.

```sh
git clone https://github.com/ysankpia/logilight.git
cd logilight
cargo build --release
./target/release/logilight install     # background agent
./scripts/build-gui.sh                 # menu bar app in /Applications
```

Building the app needs the **Command Line Tools**, not Xcode. `xcode-select -p`
should print `/Library/Developer/CommandLineTools`.

`install` does four things:

1. Creates `~/Library/Application Support/logilight/config.toml` if missing.
2. Installs a minimal agent bundle under the same directory and signs it with a
   stable local certificate.
3. Registers `~/Library/LaunchAgents/com.luhui.logilight.plist` and starts it.
4. Asks for Input Monitoring the first time.

The grant is tied to the certificate, so rebuilding keeps it.

## Using it

The app lives in the menu bar. Closing the window hides it; the switch keeps
working. The menu bar item opens the window and offers the same switch.

The window shows what the lights are doing and one control:

- **Lights** on means the LED is on and the device is in charge.
- **Lights** off writes black and holds it. Nothing else turns the lights back
  on.

The switch reads its position from the daemon on every refresh, so a change made
from the menu bar or the CLI shows up in the window.

The footer has the language choice, a link to Input Monitoring, and a button
that restarts the agent.

### The one permission macOS requires

Opening a HID device from a background process needs
**System Settings → Privacy & Security → Input Monitoring**. The grant belongs to
the agent, not to the settings app, because the agent is the only process that
opens the mouse. A rebuild re-signs with the same certificate and keeps it.

If a rebuild ever loses the grant:

```sh
tccutil reset ListenEvent com.luhui.logilight
./target/release/logilight install
```

Then approve the prompt once.

## CLI

```sh
logilight status              # switch position, last change, devices, live colour
logilight doctor              # permission, device inventory, switch position
logilight daemon --once       # apply the switch once and exit
```

The installed binary:

```sh
"$HOME/Library/Application Support/logilight/LogiLight.app/Contents/MacOS/logilight" status
```

The CLI has no `on` or `off`. The switch lives in the app, which talks to the
daemon over `~/Library/Application Support/logilight/control.sock`. One request
per connection, one line of JSON back:

```sh
printf 'off\n' | nc -U "$HOME/Library/Application Support/logilight/control.sock"
```

Commands: `status`, `on`, `off`, `reload`.

## Config

Edit `~/Library/Application Support/logilight/config.toml`, then restart the
agent:

```sh
launchctl kickstart -k gui/$(id -u)/com.luhui.logilight
```

```toml
verbose = true

[devices]
names = []                 # case-insensitive substrings; empty = every lighting device
product_ids = []           # e.g. [49291] for 0xc08b

[reapply]
interval_seconds = 20      # re-check the switch position this often
on_arrival = true          # re-apply when the mouse appears

[restore]
fallback = "ffffff"        # only for a device that cannot take its LEDs back
```

A config written by an older build still carries a `[schedule]` table. The daemon
ignores it. Delete the table when you edit the file.

## Logs

```sh
tail -f "$HOME/Library/Application Support/logilight/log/logilight.log"
```

Each line has a timestamp. Every switch change, startup, arrival and re-apply is
recorded, and control requests name the process that sent them.

## How it works

```
launchd ──> LogiLight.app/Contents/MacOS/logilight daemon
                              │
                              ├─ reads the switch position from state.json
                              ├─ startup, device arrival, every 20 s: reconcile
                              └─ off: write #000000; on: release 0x8071 control
```

- Discovery and routing come from `openlogi-hid`.
- Writes use `set_keyboard_color`, which drives `0x8070 ColorLedEffects` with
  volatile persistence and falls back to `0x8071`, `0x8081`, `0x8080`.
- Turning the lights on clears the software-control byte in `0x8071` for every
  cluster, so the firmware effect returns. The tool never has to know what the
  effect was.
- A device that cannot release the LEDs is repainted from `state.json`'s
  captured colour, or `restore.fallback`.

`state.json` holds one truth, `lit`, plus the last action, the devices that
accepted the last write, and the captured colours. A state written by the
scheduled build is migrated on load: its `manual` or `phase` value becomes `lit`.

## Uninstall

```sh
./target/release/logilight uninstall          # stop + remove agent and app
./target/release/logilight uninstall --purge  # also delete config, state, logs
```

Remove “LogiLight” from Input Monitoring afterwards if you like.

## Troubleshooting

**The switch does nothing.** Check Input Monitoring is on for “LogiLight”, then
run `logilight doctor`. It prints `input monitoring: granted` or `NOT granted`.

**“Failed to match existing code requirement” in Console.** A stale TCC row from
an ad-hoc-signed build. Run `tccutil reset ListenEvent com.luhui.logilight`, then
`logilight install` and approve once.

**The lights come back after sleep.** The colour write is volatile. The daemon
re-applies on arrival and on the interval in `[reapply]`. A shorter interval
catches firmware replays faster.

**It fights G HUB.** Both programs can drive the same HID device. G HUB keeps
ownership of effects and DPI; close it while you change the switch if the two
disagree.

## Notes

- Restoring the lights means releasing the LEDs. If G HUB is closed, the mouse
  shows its onboard effect.
- Only devices matching the filter are touched. The same write path works for
  HID++ keyboards.

## Releasing

`main` is protected: direct pushes are rejected, and both CI jobs must pass on
the pull request.

1. Add user-visible changes to `## [Unreleased]` in `CHANGELOG.md` as you go.
2. Before tagging, rename that section to the new version and date, add a fresh
   `## [Unreleased]` above it, and bump `version` in `Cargo.toml` and
   `CFBundleShortVersionString` in `scripts/build-gui.sh`.
3. Update the compare links at the bottom of `CHANGELOG.md`.
4. Tag and release:

   ```sh
   git tag -a v0.2.0 -m "v0.2.0"
   git push origin v0.2.0
   gh release create v0.2.0 --title "v0.2.0" --notes-file notes.md
   ```

Versions follow [SemVer](https://semver.org/): `0.x` treats any behaviour change
as minor. Releases are source-only.

## 中文速览

LogiLight 是 macOS 上的一个罗技鼠标灯光开关：关掉就一直关着，打开就恢复
鼠标自己的灯效，没有任何定时，不会自己亮起来。

- 安装：`cargo build --release`，`./target/release/logilight install` 装后台服务，
  `./scripts/build-gui.sh` 把菜单栏应用装到 `/Applications`。
- 窗口里只有一个「灯光」开关，改完立即生效；菜单栏菜单也能切换。
- 首次安装需要在「系统设置 → 隐私与安全性 → 输入监控」勾选 LogiLight，
  授权跟证书绑定，之后更新不用重新授权。
- 配置在 `~/Library/Application Support/logilight/config.toml`，改完
  `launchctl kickstart -k gui/$(id -u)/com.luhui.logilight` 生效。
- 命令行：`logilight status`、`logilight doctor`、`logilight daemon --once`。

## Contributing

- [CONTRIBUTING.md](CONTRIBUTING.md) covers setup, the checks CI runs, and the
  commit style.
- [SECURITY.md](SECURITY.md) explains how to report a vulnerability.
- [CHANGELOG.md](CHANGELOG.md) lists what changed in each release.

## License

MIT. See [LICENSE](LICENSE).
