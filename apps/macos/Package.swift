// swift-tools-version: 6.0
import PackageDescription
import Foundation

let repositoryRoot = URL(fileURLWithPath: #filePath)
    .deletingLastPathComponent()
    .deletingLastPathComponent()
    .deletingLastPathComponent()
let coreLibrarySearchPaths = [
    repositoryRoot.appendingPathComponent("core/target/aarch64-apple-darwin/release").path,
    repositoryRoot.appendingPathComponent("core/target/x86_64-apple-darwin/release").path,
]

let package = Package(
    name: "xopc",
    platforms: [.macOS(.v15)],
    products: [.executable(name: "xopc", targets: ["XOpc"])],
    targets: [
        .target(name: "CXOpc"),
        .executableTarget(
            name: "XOpc",
            dependencies: ["CXOpc"],
            linkerSettings: [
                .unsafeFlags(coreLibrarySearchPaths.flatMap { ["-L", $0] }),
                .linkedLibrary("xopc_core"),
            ]
        ),
    ]
)
