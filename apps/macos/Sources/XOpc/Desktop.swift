import SwiftUI

@main @MainActor
final class Desktop: NSObject, NSApplicationDelegate, NSWindowDelegate {
    private let library = Library()
    private var window: NSWindow!
    private var closeApproved = false

    static func main() {
        let app = NSApplication.shared
        let delegate = Desktop()
        app.setActivationPolicy(.regular)
        app.delegate = delegate
        withExtendedLifetime(delegate) { app.run() }
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        let saved = UserDefaults.standard.string(forKey: AppAppearance.key)
        (saved.flatMap(AppAppearance.init(rawValue:)) ?? .light).apply()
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
        window.delegate = self
        window.center()
        window.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
        if let folder = CommandLine.arguments.dropFirst().first(where: { $0.hasPrefix("/") }) {
            library.load(folder)
        }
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
        guard library.mayClose() else { return false }
        closeApproved = true
        library.deliveries.removeAll()
        library.form = library.baseline
        library.creating = false
        library.draft = library.selected?.content ?? ""
        return true
    }
    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }
    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        closeApproved || library.mayClose() ? .terminateNow : .terminateCancel
    }
}

extension Notification.Name {
    static let findMemory = Notification.Name("xopc.find")
}
