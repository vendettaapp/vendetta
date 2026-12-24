// swift-tools-version: 6.2
import Foundation
import PackageDescription

/// Made by runtime/build-java.sh. Without it the app can't run extensions itself, only read through a server.
let java = "../runtime/out/OpenJDKRuntime.xcframework"
let hasJava = FileManager.default.fileExists(atPath: "\(Context.packageDirectory)/\(java)")

let package = Package(
    name: "Vendetta",
    platforms: [.iOS(.v17)],
    products: [.library(name: "Vendetta", targets: ["Vendetta"])],
    targets: [
        // Both are made by scripts/build-ios.sh from the Rust core.
        .binaryTarget(name: "vendetta_coreFFI", path: "VendettaFFI.xcframework"),
        .target(
            name: "VendettaCore",
            dependencies: ["vendetta_coreFFI"],
            swiftSettings: [.swiftLanguageMode(.v5)],
            linkerSettings: [.linkedLibrary("sqlite3")]
        ),
        .target(
            name: "Vendetta",
            dependencies: ["VendettaCore"] + (hasJava ? ["JavaBridge"] : []),
            resources: [.copy("Resources/Trackers")],
            swiftSettings: [.defaultIsolation(MainActor.self)]
        ),
    ] + (hasJava ? [
        .binaryTarget(name: "OpenJDKRuntime", path: java),
        .target(
            name: "JavaBridge",
            dependencies: ["OpenJDKRuntime"],
            linkerSettings: [.linkedFramework("CoreGraphics"), .linkedFramework("ImageIO")]
        ),
    ] : []),
    // Said here, because Apple's compiler takes an older one than Linux's.
    cxxLanguageStandard: .gnucxx17
)
