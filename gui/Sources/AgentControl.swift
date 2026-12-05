// Privacy settings and restarting the daemon.

import Cocoa

extension AppDelegate {
    @objc func openPrivacy() {
        let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_ListenEvent")!
        NSWorkspace.shared.open(url)
    }

    @objc func restartAgent() {
        let domain = "gui/\(getuid())/com.luhui.logilight"
        var status = launchctl(["kickstart", "-k", domain])
        if status != 0 {
            let plist = NSHomeDirectory() + "/Library/LaunchAgents/com.luhui.logilight.plist"
            status = launchctl(["bootstrap", "gui/\(getuid())", plist])
        }
        if status != 0 {
            present(strings.agentDownHint)
        }
        DispatchQueue.main.asyncAfter(deadline: .now() + 12) { [weak self] in
            self?.refresh()
        }
    }

    func launchctl(_ arguments: [String]) -> Int32 {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: "/bin/launchctl")
        process.arguments = arguments
        process.standardOutput = FileHandle.nullDevice
        process.standardError = FileHandle.nullDevice
        do {
            try process.run()
        } catch {
            return -1
        }
        process.waitUntilExit()
        return process.terminationStatus
    }
}
