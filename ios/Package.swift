// swift-tools-version: 6.2
import Foundation
import PackageDescription

/// Built by runtime/build-java.sh. Without it the app can't run extensions and only reads from servers and files.
let java = "../runtime/out/OpenJDKRuntime.xcframework"
let hasJava = FileManager.default.fileExists(atPath: "\(Context.packageDirectory)/\(java)")

let package = Package(
    name: "Vendetta",
    platforms: [.iOS(.v17)],
    products: [
        .library(name: "Vendetta", targets: ["Vendetta"]),
        // App extensions, which xtool embeds in the app.
        .library(name: "VendettaWidgets", targets: ["VendettaWidgets"]),
        .library(name: "VendettaShare", targets: ["VendettaShare"]),
    ],
    targets: [
        // scripts/build-ios.sh generates the framework and VendettaCore from the Rust core.
        .binaryTarget(name: "vendetta_coreFFI", path: "VendettaFFI.xcframework"),
        .target(
            name: "VendettaCore",
            dependencies: ["vendetta_coreFFI"],
            swiftSettings: [.swiftLanguageMode(.v5)],
            linkerSettings: [.linkedLibrary("sqlite3")]
        ),
        .target(
            name: "Vendetta",
            dependencies: ["VendettaCore", "WidgetShare"] + (hasJava ? ["JavaBridge"] : []),
            resources: [.copy("Resources/Trackers")],
            swiftSettings: [.defaultIsolation(MainActor.self)]
        ),
        // Code shared by the app and the widgets. It can't use the core, which needs more memory than iOS allows widgets.
        .target(name: "WidgetShare"),
        // Nothing references `_main` directly, because the system's entry point for app extensions looks it up. Without `-u` the linker drops all code.
        .target(name: "VendettaWidgets", dependencies: ["WidgetShare"], linkerSettings: [.unsafeFlags(["-Xlinker", "-u", "-Xlinker", "_main"])]),
        // The entry in the share sheet. Only its Info.plist names the class, so it needs `-u` too.
        .target(name: "VendettaShare", linkerSettings: [.unsafeFlags(["-Xlinker", "-u", "-Xlinker", "_OBJC_CLASS_$_ShareController"])]),
    ] + (hasJava ? [
        .binaryTarget(name: "OpenJDKRuntime", path: java),
        .target(
            name: "JavaBridge",
            dependencies: ["OpenJDKRuntime"],
            linkerSettings: [.linkedFramework("CoreGraphics"), .linkedFramework("ImageIO")]
        ),
    ] : []),
    // Set explicitly, because Apple's clang defaults to an older standard than the one on Linux.
    cxxLanguageStandard: .gnucxx17
)
