import SwiftUI
import ImageIO
import UniformTypeIdentifiers

enum LogoCodec {
    static let limit = 524_288
    private static let edge = 256

    static func png(from url: URL) -> String? {
        guard let source = CGImageSourceCreateWithURL(url as CFURL, nil),
              let type = CGImageSourceGetType(source) as String?,
              [UTType.png.identifier, UTType.jpeg.identifier].contains(type),
              let thumbnail = thumbnail(source),
              CGImageSourceGetStatusAtIndex(source, 0) == .statusComplete,
              let space = CGColorSpace(name: CGColorSpace.sRGB),
              let canvas = CGContext(data: nil, width: edge, height: edge, bitsPerComponent: 8,
                                     bytesPerRow: edge * 4, space: space,
                                     bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return nil }
        let side = CGFloat(edge)
        let scale = side / CGFloat(max(thumbnail.width, thumbnail.height))
        let width = CGFloat(thumbnail.width) * scale
        let height = CGFloat(thumbnail.height) * scale
        canvas.clear(CGRect(x: 0, y: 0, width: side, height: side))
        canvas.interpolationQuality = .high
        canvas.draw(thumbnail, in: CGRect(x: (side - width) / 2, y: (side - height) / 2, width: width, height: height))
        let data = NSMutableData()
        guard let image = canvas.makeImage(),
              let destination = CGImageDestinationCreateWithData(data, UTType.png.identifier as CFString, 1, nil)
        else { return nil }
        CGImageDestinationAddImage(destination, image, nil)
        guard CGImageDestinationFinalize(destination) else { return nil }
        let encoded = (data as Data).base64EncodedString()
        return encoded.utf8.count <= limit ? encoded : nil
    }

    static func preview(_ encoded: String) -> CGImage? {
        guard !encoded.isEmpty, encoded.utf8.count <= limit,
              let data = Data(base64Encoded: encoded),
              let source = CGImageSourceCreateWithData(data as CFData, nil),
              CGImageSourceGetType(source) as String? == UTType.png.identifier else { return nil }
        return thumbnail(source)
    }

    private static func thumbnail(_ source: CGImageSource) -> CGImage? {
        let options: [CFString: Any] = [
            kCGImageSourceCreateThumbnailFromImageAlways: true,
            kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceThumbnailMaxPixelSize: edge
        ]
        return CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary)
    }
}

struct RoundAvatar: View {
    let name: String
    let logo: String
    let size: CGFloat
    var label = "公司标志"

    var body: some View {
        Group {
            if let picture = LogoCodec.preview(logo) {
                Image(decorative: picture, scale: 1)
                    .resizable().scaledToFill()
                    .background(Color.primary.opacity(0.04))
            } else {
                Text(name.isEmpty ? "x" : String(name.prefix(1)))
                    .font(.system(size: size * 0.44, weight: .semibold))
                    .foregroundStyle(.white)
                    .frame(width: size, height: size).brandGlass(size / 2)
            }
        }.frame(width: size, height: size).clipShape(Circle()).accessibilityLabel(label)
    }
}

struct LogoEditor: View {
    @Bindable var library: Library
    private var employee: Bool { library.form.action == "employee" }
    private var label: String { employee ? "员工头像" : "公司标志" }
    private var image: Binding<String> { employee ? $library.form.avatar : $library.form.logo }

    var body: some View {
        HStack(spacing: 20) {
            RoundAvatar(name: employee ? library.form.name : library.form.company, logo: image.wrappedValue, size: 84, label: label)
            VStack(alignment: .leading, spacing: 10) {
                Text(employee ? label : "公司 LOGO").font(.headline)
                Text("PNG 或 JPG，等比缩放至 256 × 256，保存后生效。")
                    .foregroundStyle(.secondary)
                HStack {
                    IconButton((image.wrappedValue.isEmpty ? "选择" : "更换") + label, "photo", action: choose)
                    IconButton(employee ? "恢复默认头像" : "恢复默认标志", "arrow.uturn.backward") { image.wrappedValue = ""; library.warning = nil }
                        .disabled(image.wrappedValue.isEmpty)
                }
            }
        }.padding(.vertical, 10)
    }

    private func choose() {
        let panel = NSOpenPanel()
        panel.allowedContentTypes = [.png, .jpeg]
        panel.allowsMultipleSelection = false
        panel.canChooseDirectories = false
        panel.prompt = "使用图片"
        guard panel.runModal() == .OK, let url = panel.url else { return }
        guard let encoded = LogoCodec.png(from: url) else {
            library.warning = "无法处理图片，请选择完整的 PNG 或 JPG 文件。"
            return
        }
        library.warning = nil
        image.wrappedValue = encoded
    }
}
