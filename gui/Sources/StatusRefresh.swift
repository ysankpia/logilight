// Reading the agent's status and putting it on screen.

import Cocoa

/// The daemon's status reply, narrowed once where it crosses the socket.
struct LightingStatus {
    let lit: Bool
    let devices: [String]
    let action: String?
    let permission: Bool

    init(_ reply: [String: Any]) {
        lit = reply["lit"] as? Bool ?? false
        devices = reply["devices"] as? [String] ?? []
        let action = reply["action"] as? String
        self.action = action?.isEmpty == false ? action : nil
        permission = reply["permission"] as? Bool ?? false
    }

    var hasDevice: Bool {
        !devices.isEmpty
    }

    /// What the lights are doing, in the reader's language.
    func headline(_ text: Strings) -> String {
        if !hasDevice { return text.statusNoDevice }
        return lit ? text.statusOnLine : text.statusOffLine
    }

    /// "Last · Lights are off · manual", or empty when there is nothing to say.
    func lastAction(_ text: Strings) -> String {
        // With no mouse in reach the lighting state is unknown, so name none.
        guard hasDevice, let action else { return "" }
        let state = lit ? text.statusOnLine : text.statusOffLine
        return String(format: text.lastAction, state, text.actionName(action))
    }
}

extension AppDelegate {
    /// Poll the agent every two seconds in the common run loop mode, so a menu
    /// or an alert does not leave the window showing stale lights.
    func startRefreshTimer() {
        refreshTimer?.invalidate()
        let timer = Timer(timeInterval: 2, repeats: true) { [weak self] _ in
            self?.refresh()
        }
        RunLoop.main.add(timer, forMode: .common)
        refreshTimer = timer
    }

    func refresh() {
        guard !busy else { return }
        let text = strings
        // The window can be hidden while the refresh timer keeps running, so
        // only touch the window's controls when there is a window to touch.
        guard window != nil, statusLabel != nil else { return }

        guard let reply = sendToAgent("status") else {
            statusLabel.stringValue = text.agentDown
            detailLabel.stringValue = String(format: text.agentDownHint, Int(getuid()))
            permissionLabel.isHidden = true
            statusDot.layer?.backgroundColor = Palette.dotOff.cgColor
            lightsSwitch.isEnabled = false
            lightsSwitch.state = .off
            updateStatusItem(nil)
            return
        }

        let status = LightingStatus(reply)
        updateStatusItem(status)

        statusLabel.stringValue = status.headline(text)
        // The one accent in the window: amber means the LEDs are on.
        statusDot.layer?.backgroundColor = (status.hasDevice && status.lit
            ? Palette.accent
            : Palette.dotOff).cgColor
        detailLabel.stringValue = status.lastAction(text)
        permissionLabel.isHidden = status.permission

        // The switch mirrors the agent, not the last click: a change made from
        // the menu bar or the CLI shows up on the next poll.
        lightsSwitch.isEnabled = true
        lightsSwitch.state = status.lit ? .on : .off
    }

    /// Keep the menu bar item honest: a tooltip names the current state, and the
    /// icon dims when the lights are off, so the menu bar alone tells the story.
    func updateStatusItem(_ status: LightingStatus?) {
        guard let button = statusItem?.button else { return }
        guard let status else {
            button.appearsDisabled = false
            button.toolTip = strings.agentDown
            return
        }
        button.appearsDisabled = !status.hasDevice || !status.lit
        button.toolTip = status.headline(strings)
    }
}
