import UIKit
import VendettaCore

/// Keeps pages clear of the camera in the screen.
// parity: reader.camera
enum CameraArea {
    /// How far `picture` has to give way in `view`, which fills the screen.
    static func insets(for picture: CGRect, in view: UIView) -> UIEdgeInsets {
        guard let window = view.window, Orientation.screenHasCutout else { return .zero }
        let (size, safeArea) = (view.bounds.size, window.safeAreaInsets)
        // iOS only says how deep the camera reaches into the screen. In landscape it says so for both sides, although only one has a camera.
        let camera: CGRect? = switch window.windowScene?.effectiveGeometry.interfaceOrientation {
        case .landscapeRight: CGRect(x: 0, y: 0, width: safeArea.left, height: size.height)
        case .landscapeLeft: CGRect(x: size.width - safeArea.right, y: 0, width: safeArea.right, height: size.height)
        case .portrait: CGRect(x: 0, y: 0, width: size.width, height: safeArea.top)
        case .portraitUpsideDown, .unknown, nil: nil
        @unknown default: nil
        }
        guard let camera, !camera.isEmpty else { return .zero }
        let insets = cameraInsets(picture: picture.screenRect, cameras: [camera.screenRect], width: size.width, height: size.height)
        return UIEdgeInsets(top: insets.top, left: insets.left, bottom: insets.bottom, right: insets.right)
    }

    /// Runs `changed` when the device is turned from one landscape side to the other, which no view is told about.
    static func observe(_ view: UIView, _ changed: @escaping @MainActor () -> Void) -> NSKeyValueObservation? {
        view.window?.windowScene?.observe(\.effectiveGeometry) { _, _ in Task { @MainActor in changed() } }
    }
}

private extension CGRect {
    var screenRect: ScreenRect { ScreenRect(left: minX, top: minY, right: maxX, bottom: maxY) }
}
