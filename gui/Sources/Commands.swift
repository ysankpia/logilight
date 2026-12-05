// Sending a command to the agent and reporting what came back.

import Cocoa

extension AppDelegate {
    func run(_ command: String, describe: String) {
        busy = true
        guard let reply = sendToAgent(command) else {
            busy = false
            present(String(format: strings.notRunning, describe))
            // Snap the switch back to what the daemon actually holds.
            refresh()
            return
        }
        if let error = reply["error"] as? String {
            busy = false
            present(error)
            refresh()
            return
        }
        // Clear the flag first: refresh() skips while a command is in flight.
        busy = false
        refresh()
    }

    func present(_ message: String) {
        let alert = NSAlert()
        alert.messageText = strings.windowTitle
        alert.informativeText = message
        alert.alertStyle = .warning
        alert.runModal()
    }

    /// The switch is set from `status`, so a click means one command.
    @objc func lightsChanged() {
        guard !busy else { return }
        let on = lightsSwitch.state == .on
        run(on ? "on" : "off", describe: on ? strings.actionOn : strings.actionOff)
    }
}
