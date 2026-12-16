// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "xopc",
    platforms: [.macOS(.v15)],
    products: [.executable(name: "xopc", targets: ["XOpc"])],
    targets: [
        .target(name: "CXOpc"),
        .executableTarget(name: "XOpc", dependencies: ["CXOpc"]),
    ]
)
