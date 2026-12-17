import Foundation

struct MCPConfiguration {
    enum Format: String, CaseIterable {
        case codex = "ChatGPT 本地执行器 · TOML"
        case standard = "通用 · JSON"
    }

    private struct Server: Encodable {
        let command: String
        let args: [String]
    }

    let workspace: String
    let project: String
    let format: Format
    let command: String
    var client: String?
    var editable = false

    static var bundledCommand: String {
        Bundle.main.bundleURL.appendingPathComponent("Contents/Helpers/xopc-mcp").path
    }

    // Empty selection omits --project. Never silently widen an invalid selection.
    var projectError: String? {
        let scalars = project.unicodeScalars
        guard let first = scalars.first, let last = scalars.last else { return nil }
        if project.utf8.count > 255 { return "项目名超过 255 个 UTF-8 字节。" }
        if first.properties.isWhitespace || last.properties.isWhitespace { return "项目名首尾不能包含空白。" }
        if first == "." || last == "." { return "项目名不能以点号开头或结尾。" }
        if project.utf8.starts(with: [45, 45]) { return "项目名不能以 -- 开头。" }
        let forbidden = CharacterSet(charactersIn: #"/\:*?"<>|"#)
        if scalars.contains(where: { forbidden.contains($0) || $0.properties.generalCategory == .control }) {
            return "项目名包含路径分隔符、保留符号或控制字符。"
        }
        return nil
    }

    func render() throws -> String {
        if let projectError {
            throw NSError(domain: "xopc.mcp", code: 1, userInfo: [NSLocalizedDescriptionKey: projectError])
        }
        var args = ["--workspace", workspace]
        if let target = format == .codex ? "codex" : client {
            args += ["--client", target == "trae_cn" ? "trae" : target]
        }
        if !project.isEmpty { args += ["--project", project] }
        if editable { args.append("--allow-edit") }
        switch format {
        case .codex:
            let values = args.map(Self.tomlLiteral).joined(separator: ", ")
            return """
            [mcp_servers.xopc]
            command = \(Self.tomlLiteral(command))
            args = [\(values)]
            """
        case .standard:
            let encoder = JSONEncoder()
            encoder.outputFormatting = [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes]
            let data = try encoder.encode(["mcpServers": ["xopc": Server(command: command, args: args)]])
            return String(decoding: data, as: UTF8.self)
        }
    }

    private static func tomlLiteral(_ text: String) -> String {
        var value = "\""
        for scalar in text.unicodeScalars {
            switch scalar.value {
            case 34, 92: value += "\\" + String(scalar)
            case 0...31, 127: value += String(format: "\\u%04X", scalar.value)
            default: value.unicodeScalars.append(scalar)
            }
        }
        return value + "\""
    }
}
