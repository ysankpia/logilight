// Every string the window shows, in one place per language.

import Cocoa

/// Every string the window shows, in one place per language.
struct Strings {
    let code: String
    let displayName: String

    let windowTitle: String
    let agentDown: String
    let agentDownHint: String
    let noPermission: String

    let rowLights: String
    let languageSystem: String

    let openPrivacy: String
    let restartAgent: String

    let notRunning: String
    let actionOff: String
    let actionOn: String
    let actionManual: String
    let actionStartup: String
    let actionArrival: String
    let menuAbout: String
    let menuQuit: String

    /// Headline: what the lights are doing right now.
    let statusOnLine: String
    let statusOffLine: String
    let statusNoDevice: String
    let lastAction: String

    /// Menu bar item: reopen the window.
    let menuOpenWindow: String
    /// Menu bar items that set the lights.
    let menuOff: String
    let menuOn: String

    /// The daemon's `action` word in the reader's language.
    func actionName(_ raw: String) -> String {
        switch raw {
        case "manual": return actionManual
        case "startup": return actionStartup
        case "arrival": return actionArrival
        default: return raw
        }
    }

    static let english = Strings(
        code: "en",
        displayName: "English",
        windowTitle: "LogiLight",
        agentDown: "Agent is not running",
        agentDownHint: "Use “Restart agent”, or run: launchctl kickstart -k gui/%d/com.luhui.logilight",
        noPermission: "Input Monitoring is NOT granted — the agent cannot reach the mouse.",
        rowLights: "Lights",
        languageSystem: "Follow system",
        openPrivacy: "System permissions…",
        restartAgent: "Restart agent",
        notRunning: "The agent is not running, so %@ did nothing.",
        actionOff: "turning the lights off",
        actionOn: "turning the lights on",
        actionManual: "manual",
        actionStartup: "startup",
        actionArrival: "arrival",
        menuAbout: "About LogiLight",
        menuQuit: "Quit LogiLight",
        statusOnLine: "Lights are on",
        statusOffLine: "Lights are off",
        statusNoDevice: "No mouse found",
        lastAction: "Last · %1$@ · %2$@",
        menuOpenWindow: "Open LogiLight",
        menuOff: "Turn lights off",
        menuOn: "Turn lights on"
    )

    static let chinese = Strings(
        code: "zh-Hans",
        displayName: "简体中文",
        windowTitle: "LogiLight 灯光控制",
        agentDown: "后台服务未运行",
        agentDownHint: "点“重启服务”，或运行：launchctl kickstart -k gui/%d/com.luhui.logilight",
        noPermission: "尚未授予“输入监控”权限，后台服务无法访问鼠标。",
        rowLights: "灯光",
        languageSystem: "跟随系统",
        openPrivacy: "系统权限设置…",
        restartAgent: "重启服务",
        notRunning: "后台服务未运行，%1$@没有执行。",
        actionOff: "关闭灯光",
        actionOn: "打开灯光",
        actionManual: "手动",
        actionStartup: "启动",
        actionArrival: "接入",
        menuAbout: "关于 LogiLight",
        menuQuit: "退出 LogiLight",
        statusOnLine: "灯光已打开",
        statusOffLine: "灯光已关闭",
        statusNoDevice: "未找到鼠标",
        lastAction: "上次操作 · %1$@ · %2$@",
        menuOpenWindow: "打开 LogiLight",
        menuOff: "关闭灯光",
        menuOn: "打开灯光"
    )

    static func resolve() -> Strings {
        let stored = UserDefaults.standard.string(forKey: languageKey) ?? "auto"
        if stored == "auto" {
            let preferred = Locale.preferredLanguages.first ?? "en"
            return preferred.hasPrefix("zh") ? .chinese : .english
        }
        return stored.hasPrefix("zh") ? .chinese : .english
    }
}
