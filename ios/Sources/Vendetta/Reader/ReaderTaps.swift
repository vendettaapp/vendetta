import Foundation
import UIKit
import VendettaCore

/// Taps, double taps and long presses, the same in every mode.
final class ReaderTaps: NSObject, UIGestureRecognizerDelegate {
    private unowned let view: UIView
    private let model: ReaderModel
    private let zoom: (UITapGestureRecognizer) -> Void
    private let page: (CGPoint) -> ReaderPage?
    /// Whether the pages are moving by themselves. A touch then only stops them.
    private let isMoving: () -> Bool
    private let two = UITapGestureRecognizer()

    init(_ view: UIView, model: ReaderModel, isMoving: @escaping () -> Bool, page: @escaping (CGPoint) -> ReaderPage?,
         zoom: @escaping (UITapGestureRecognizer) -> Void) {
        (self.view, self.model, self.isMoving, self.page, self.zoom) = (view, model, isMoving, page, zoom)
        super.init()
        let one = UITapGestureRecognizer(target: self, action: #selector(tap))
        two.addTarget(self, action: #selector(doubleTap))
        two.numberOfTapsRequired = 2
        one.require(toFail: two)
        let long = UILongPressGestureRecognizer(target: self, action: #selector(press))
        for gesture in [one, two, long] {
            gesture.delegate = self
            view.addGestureRecognizer(gesture)
        }
    }

    /// From 0 to 1 on the screen, wherever a scroll view has scrolled to.
    private func place(_ point: CGPoint) -> (x: Double, y: Double) {
        let bounds = view.bounds
        return ((point.x - bounds.minX) / max(bounds.width, 1), (point.y - bounds.minY) / max(bounds.height, 1))
    }

    func gestureRecognizer(_ gesture: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
        if touch.view is UIControl || isMoving() { return false }
        // The card between chapters has buttons and sees to its own taps.
        var parent = touch.view
        while let view = parent, view !== self.view {
            if view is TurnView { return false }
            parent = view.superview
        }
        guard gesture === two else { return true }
        // Turning pages can't wait to see whether a second tap follows.
        let (x, y) = place(touch.location(in: view))
        return model.options.doubleTapZooms && (model.showsControls || model.step(x: x, y: y) == 0)
    }

    @objc private func tap(_ gesture: UITapGestureRecognizer) {
        let (x, y) = place(gesture.location(in: view))
        model.tap(x: x, y: y)
    }
    @objc private func doubleTap(_ gesture: UITapGestureRecognizer) { zoom(gesture) }
    @objc private func press(_ gesture: UILongPressGestureRecognizer) {
        guard gesture.state == .began, let page = page(gesture.location(in: view)), page.isLoaded else { return }
        if AppSettings.shared.vibrates { UIImpactFeedbackGenerator(style: .medium).impactOccurred() }
        model.menu = page
    }
}
