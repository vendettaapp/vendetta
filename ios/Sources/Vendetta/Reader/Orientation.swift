import UIKit
import VendettaCore

/// Which ways up the app may be.
// parity: reader.screen
enum Orientation {
    private(set) static var allowed = UIInterfaceOrientationMask.allButUpsideDown

    static func allow(_ rotation: ReaderRotation) {
        allowed = switch rotation {
        case .free: .allButUpsideDown
        case .portrait: .portrait
        case .landscape: .landscape
        }
        for case let scene as UIWindowScene in UIApplication.shared.connectedScenes {
            if rotation != .free { scene.requestGeometryUpdate(.iOS(interfaceOrientations: allowed)) }
            var controller = scene.keyWindow?.rootViewController
            while let shown = controller {
                shown.setNeedsUpdateOfSupportedInterfaceOrientations()
                controller = shown.presentedViewController
            }
        }
    }
}
