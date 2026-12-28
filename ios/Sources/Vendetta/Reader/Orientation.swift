import UIKit
import VendettaCore

/// Limits the orientations of the app while a series is open that needs a certain one.
// parity: reader.screen
enum Orientation {
    private(set) static var allowed = UIInterfaceOrientationMask.allButUpsideDown
    /// The orientation to return to after that series.
    private static var previous: UIInterfaceOrientation?

    /// Whether the camera is within the screen. Only those iPhones have a home indicator.
    static var screenHasCutout: Bool {
        let window = UIApplication.shared.connectedScenes.compactMap { ($0 as? UIWindowScene)?.keyWindow }.first
        return UIDevice.current.userInterfaceIdiom == .phone && window.map { $0.safeAreaInsets.bottom > 0 } == true
    }

    static func allow(_ rotation: ReaderRotation) {
        allowed = switch rotation {
        case .free: .allButUpsideDown
        case .portrait: .portrait
        case .landscape: .landscape
        }
        for case let scene as UIWindowScene in UIApplication.shared.connectedScenes {
            if rotation != .free {
                previous = previous ?? scene.effectiveGeometry.interfaceOrientation
                scene.requestGeometryUpdate(.iOS(interfaceOrientations: allowed))
            }
            var controller = scene.keyWindow?.rootViewController
            while let shown = controller {
                shown.setNeedsUpdateOfSupportedInterfaceOrientations()
                controller = shown.presentedViewController
            }
            // With the rotation lock on, nothing turns back by itself. The lock of an iPhone is always upright.
            if rotation == .free, let previous, previous.isPortrait || UIDevice.current.userInterfaceIdiom == .pad, scene.effectiveGeometry.interfaceOrientation != previous {
                // The views have to allow the orientation first.
                Task { scene.requestGeometryUpdate(.iOS(interfaceOrientations: UIInterfaceOrientationMask(rawValue: 1 << previous.rawValue))) }
            }
        }
        if rotation == .free { previous = nil }
    }
}
