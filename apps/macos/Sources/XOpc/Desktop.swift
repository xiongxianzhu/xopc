import SwiftUI

@main @MainActor
final class Desktop: NSObject, NSApplicationDelegate, NSWindowDelegate {
    private let library = Library()
    private var window: NSWindow!
    private lazy var statusItem = NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength)
    static let quitOnCloseKey = "xopc.quitOnClose"

    static func main() {
        let app = NSApplication.shared
        let delegate = Desktop()
        app.setActivationPolicy(.regular)
        app.delegate = delegate
        withExtendedLifetime(delegate) { app.run() }
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        let saved = UserDefaults.standard.string(forKey: AppAppearance.key)
        let savedAppearance = saved.flatMap(AppAppearance.init(rawValue:)) ?? .light
        let main = NSMenu()
        func section(_ title: String, _ entries: [(String, Selector, String)]) {
            let menu = NSMenu(title: title)
            for (label, action, key) in entries {
                let entry = menu.addItem(withTitle: label, action: action, keyEquivalent: key)
                if action == #selector(toggleSidebar) { entry.keyEquivalentModifierMask = [.command, .control] }
                if responds(to: action) { entry.target = self }
            }
            let item = NSMenuItem()
            item.submenu = menu
            main.addItem(item)
        }
        section("xopc", [("关于 xopc", #selector(about), ""),
                            ("设置…", #selector(settings), ","),
                            ("检查更新…", #selector(updates), ""),
                            ("隐藏 xopc", #selector(NSApplication.hide(_:)), "h"),
                            ("退出 xopc", #selector(NSApplication.terminate(_:)), "q")])
        section("文件", [("打开文件夹…", #selector(choose), "o"), ("新建记忆", #selector(create), "n"),
                       ("保存", #selector(save), "s"), ("重新加载", #selector(refresh), "r"),
                       ("关闭窗口", #selector(NSWindow.performClose(_:)), "w")])
        section("编辑", [("撤销", Selector(("undo:")), "z"), ("重做", Selector(("redo:")), "Z"),
                       ("剪切", #selector(NSText.cut(_:)), "x"), ("复制", #selector(NSText.copy(_:)), "c"),
                       ("粘贴", #selector(NSText.paste(_:)), "v"), ("全选", #selector(NSText.selectAll(_:)), "a"),
                       ("搜索记忆", #selector(find), "f")])
        section("显示", [("切换侧栏", #selector(toggleSidebar), "s")])
        NSApp.mainMenu = main
        let view = NSHostingView(rootView: Workspace(library: library))
        window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 1180, height: 760),
                          styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView],
                          backing: .buffered, defer: false)
        window.title = "xopc"
        window.titlebarAppearsTransparent = true
        window.titleVisibility = .hidden
        window.isReleasedWhenClosed = false
        window.contentView = view
        let sidebar = NSTitlebarAccessoryViewController()
        sidebar.layoutAttribute = .left
        let toggle = NSHostingView(rootView: SidebarToggle(library: library))
        toggle.sizingOptions = []
        toggle.setFrameSize(NSSize(width: 40, height: 26))
        sidebar.view = toggle
        window.addTitlebarAccessoryViewController(sidebar)
        window.delegate = self
        window.center()
        savedAppearance.apply()
        if let button = statusItem.button {
            button.image = MenuBarIcon.image()
            button.toolTip = "显示 xopc 主窗口，右键可退出"
            button.setAccessibilityLabel("显示 xopc 主窗口")
            button.target = self
            button.action = #selector(statusClicked(_:))
            button.sendAction(on: [.leftMouseUp, .rightMouseUp])
        }
        window.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
        if let folder = CommandLine.arguments.dropFirst().first(where: { $0.hasPrefix("/") }) {
            library.load(folder)
        } else {
            library.restoreWorkspace()
        }
    }

    @objc private func statusClicked(_ button: NSStatusBarButton) {
        guard let event = NSApp.currentEvent,
              event.type == .rightMouseUp || event.modifierFlags.contains(.control) else {
            showWorkspace()
            return
        }
        let menu = NSMenu()
        menu.addItem(withTitle: "显示主窗口", action: #selector(showWorkspace), keyEquivalent: "").target = self
        menu.addItem(.separator())
        menu.addItem(withTitle: "退出 xopc", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q").target = NSApp
        menu.popUp(positioning: nil, at: NSPoint(x: 0, y: button.bounds.maxY), in: button)
    }

    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool {
        showWorkspace()
        return false
    }

    @objc private func showWorkspace() {
        if NSApp.activationPolicy() == .accessory {
            NSApp.setActivationPolicy(.regular)
        }
        if NSApp.isHidden { NSApp.unhide(nil) }
        NSApp.activate()
        if window.isMiniaturized { window.deminiaturize(nil) }
        window.makeKeyAndOrderFront(nil)
    }

    @objc func toggleSidebar() { NotificationCenter.default.post(name: .toggleSidebar, object: nil) }
    @objc func about() { openPanel(.about) }
    @objc func settings() { openPanel(.settings) }
    @objc func updates() { openPanel(.updates) }
    private func openPanel(_ panel: Panel) {
        NotificationCenter.default.post(name: .opcPanel, object: panel)
    }

    @objc func choose() { library.choose() }
    @objc func create() { library.newNote() }
    @objc func save() { if library.page == .memory && library.dirty { library.save() } }
    @objc func refresh() { if let folder = library.root { library.load(folder) } }
    @objc func find() { NotificationCenter.default.post(name: .findMemory, object: nil) }
    func windowShouldClose(_ sender: NSWindow) -> Bool {
        if UserDefaults.standard.bool(forKey: Self.quitOnCloseKey) {
            NSApp.terminate(nil)
        } else if statusItem.isVisible, statusItem.button != nil {
            // Only withdraw the running app from the Dock. macOS owns pinned shortcuts.
            sender.orderOut(nil)
            NSApp.setActivationPolicy(.accessory)
        } else {
            NSApp.hide(nil)
        }
        return false
    }

    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        if sender.isHidden || sender.activationPolicy() == .accessory {
            let hasDraft = library.page == .memory ? library.dirty : library.officeDirty
            if hasDraft || library.busy || library.scheduler.active || !library.scheduler.archiveFailures.isEmpty {
                showWorkspace()
            }
        }
        return library.mayClose() ? .terminateNow : .terminateCancel
    }
}

extension Notification.Name {
    static let findMemory = Notification.Name("xopc.find")
}
