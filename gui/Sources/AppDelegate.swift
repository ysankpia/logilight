// The settings window's delegate: stored state and the app lifecycle.
// Everything else lives in extensions beside this file.

import Cocoa

final class AppDelegate: NSObject, NSApplicationDelegate, NSTextFieldDelegate, NSMenuDelegate {
    var window: NSWindow!

    /// Menu bar presence: the app lives here, not in the Dock.
    var statusItem: NSStatusItem!

    var statusMenu: NSMenu!

    /// The two lighting items in the menu bar menu: on first, then off.
    var stateItems: [NSMenuItem] = []

    var statusLabel: NSTextField!

    var detailLabel: NSTextField!

    var permissionLabel: NSTextField!

    /// The amber dot that carries the state.
    var statusDot: NSView!

    /// The one control in the window: on means the LEDs are on.
    var lightsSwitch: NSSwitch!

    var languagePopup: NSPopUpButton!

    var refreshTimer: Timer?

    var busy = false

    var strings: Strings {
        Strings.resolve()
    }

    func applicationDidFinishLaunching(_: Notification) {
        buildStatusItem()
        // An accessory app shows no menu bar, but the main menu still routes
        // key equivalents, so ⌘Q and ⌘W keep working while a window is focused.
        buildMenu()
        buildWindow()
        refresh()
        startRefreshTimer()
        // Launching the app is a request to see the settings, so show the window
        // once. After that, closing it just hides it; the menu bar item stays.
        showWindow()
    }

    func applicationShouldTerminateAfterLastWindowClosed(_: NSApplication) -> Bool {
        false
    }

    /// Closing the window hides it. Nothing is torn down: the refresh timer
    /// keeps the menu bar item honest while the window is closed.
    func windowWillClose(_: Notification) {}
}
