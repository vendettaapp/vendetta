import Foundation
import UIKit
import VendettaCore

/// The taps, double taps, long presses and rub gestures of all modes. The core decides what each of them does.
// parity: reader.gestures
final class ReaderTaps: NSObject, UIGestureRecognizerDelegate {
    private unowned let view: UIView
    private let model: ReaderModel
    private let toggleZoom: (UIGestureRecognizer) -> Void
    private let zoomBy: (CGFloat, CGPoint) -> Void
    private let tapAndDrag = TapAndDrag()
    private let page: (CGPoint) -> ReaderPage?
    /// Whether the pages are still scrolling. A touch only stops them then.
    private let isMoving: () -> Bool
    private let doubleTapRecognizer = UITapGestureRecognizer()
    private let twoFingerTap = UITapGestureRecognizer()
    private let rubGesture = RubGesture()
    private let onErase: (EraseArea) -> Void

    /// `zoomBy` gets the zoom factor and the point of the screen that stays in place.
    /// `dragOffset` is how far the finger has scrolled the page, and `onErase` gets the rubbed area of the screen without that.
    init(_ view: UIView, model: ReaderModel, isMoving: @escaping () -> Bool, page: @escaping (CGPoint) -> ReaderPage?,
         dragOffset: @escaping () -> CGFloat, onErase: @escaping (EraseArea) -> Void, zoomBy: @escaping (CGFloat, CGPoint) -> Void, toggleZoom: @escaping (UIGestureRecognizer) -> Void) {
        (self.view, self.model, self.isMoving, self.page, self.onErase, self.zoomBy, self.toggleZoom) = (view, model, isMoving, page, onErase, zoomBy, toggleZoom)
        super.init()
        let singleTap = UITapGestureRecognizer(target: self, action: #selector(tap))
        doubleTapRecognizer.addTarget(self, action: #selector(doubleTap))
        doubleTapRecognizer.numberOfTapsRequired = 2
        singleTap.require(toFail: doubleTapRecognizer)
        tapAndDrag.addTarget(self, action: #selector(dragChanged))
        singleTap.require(toFail: tapAndDrag)
        twoFingerTap.addTarget(self, action: #selector(twoFingersTapped))
        twoFingerTap.numberOfTouchesRequired = 2
        let longPress = UILongPressGestureRecognizer(target: self, action: #selector(longPressed))
        rubGesture.addTarget(self, action: #selector(erase))
        rubGesture.dragOffset = dragOffset
        for gesture in [singleTap, doubleTapRecognizer, tapAndDrag, twoFingerTap, longPress, rubGesture] {
            gesture.delegate = self
            view.addGestureRecognizer(gesture)
        }
    }

    /// The point as a part of the screen, from 0 to 1. The bounds of a scroll view move with its content.
    private func screenPosition(_ point: CGPoint) -> (x: Double, y: Double) {
        let bounds = view.bounds
        return ((point.x - bounds.minX) / max(bounds.width, 1), (point.y - bounds.minY) / max(bounds.height, 1))
    }

    func gestureRecognizer(_ gesture: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
        if touch.view is UIControl { return false }
        // A touch only stops a scroll, but it can be the first of a double tap.
        if isMoving(), ![rubGesture, doubleTapRecognizer, tapAndDrag].contains(gesture) { return false }
        if gesture === rubGesture, !model.options.erasesByRubbing { return false }
        // A transition card handles its own taps, as it has buttons.
        var parent = touch.view
        while let view = parent, view !== self.view {
            if view is TransitionView { return false }
            parent = view.superview
        }
        if gesture === twoFingerTap { return model.options.twoFingerTap != .nothing }
        guard gesture === doubleTapRecognizer || gesture === tapAndDrag else { return true }
        if gesture === tapAndDrag, model.options.inputAction(input: .doubleTap, state: model.state) != .zoom { return false }
        let (x, y) = screenPosition(touch.location(in: view))
        return model.options.shouldWaitForDoubleTap(x: x, y: y, state: model.state)
    }

    /// The page scrolls along until the rub gesture is recognized.
    func gestureRecognizer(_ gesture: UIGestureRecognizer, shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer) -> Bool { gesture === rubGesture }
    @objc private func erase() { if rubGesture.state == .ended, !model.isMagnifying, let area = rubGesture.area { onErase(area) } }

    @objc private func tap(_ gesture: UITapGestureRecognizer) {
        let (x, y) = screenPosition(gesture.location(in: view))
        perform(.tap(x: x, y: y), gesture)
    }
    @objc private func doubleTap(_ gesture: UITapGestureRecognizer) { perform(.doubleTap, gesture) }
    @objc private func dragChanged() {
        switch tapAndDrag.state {
        case .changed: zoomBy(tapAndDrag.takeFactor(), tapAndDrag.start)
        case .ended where tapAndDrag.isTap: perform(.doubleTap, tapAndDrag)
        default: break
        }
    }
    @objc private func twoFingersTapped(_ gesture: UITapGestureRecognizer) { perform(.twoFingerTap, gesture) }
    @objc private func longPressed(_ gesture: UILongPressGestureRecognizer) {
        if gesture.state == .began { perform(.longPress, gesture) }
        guard model.isMagnifying else { return }
        if gesture.state == .changed { model.magnifierPoint = windowPosition(gesture) }
        if [.ended, .cancelled, .failed].contains(gesture.state) { model.isMagnifying = false }
    }
    /// The position on the screen. A position in the view would change with the magnification.
    private func windowPosition(_ gesture: UIGestureRecognizer) -> CGPoint {
        let (point, size) = (gesture.location(in: nil), view.window?.bounds.size ?? view.bounds.size)
        return CGPoint(x: point.x / max(size.width, 1), y: point.y / max(size.height, 1))
    }

    private func perform(_ input: ReaderInput, _ gesture: UIGestureRecognizer) {
        guard let action = model.options.inputAction(input: input, state: model.state), action != .nothing else { return }
        let page = page(gesture.location(in: view)).flatMap { $0.isLoaded ? $0 : nil }
        if [.menu, .toggleFavoritePage].contains(action), page == nil { return }
        if input == .longPress, AppSettings.shared.vibrates { UIImpactFeedbackGenerator(style: .medium).impactOccurred() }
        switch action {
        case .menu: model.menuPage = page
        case .toggleFavoritePage: if let page { Task { await model.toggleFavorite(page) } }
        case .zoom: toggleZoom(gesture)
        case .magnify: (model.magnifierPoint, model.isMagnifying) = (windowPosition(gesture), true)
        case .toggleControls, .forward, .back, .nextChapter, .previousChapter, .toggleAutomaticReading, .close, .nothing: model.perform(action)
        }
    }
}

/// Recognizes a double tap whose second tap is held and moves up or down.
// parity: reader.drag-zoom
private final class TapAndDrag: UIGestureRecognizer {
    /// The position of the second tap on the screen.
    private(set) var start = CGPoint.zero
    /// Whether the finger hasn't moved further than a tap allows.
    private(set) var isTap = true
    private var tapCount = 0
    private var touch: UITouch?
    private var lastY: CGFloat = 0
    private var factor: CGFloat = 1
    private var timeout: Task<Void, Never>?

    /// The zoom factor since the last call.
    func takeFactor() -> CGFloat {
        defer { factor = 1 }
        return factor
    }
    /// The position on the screen, without the scroll offset.
    private func screenPosition(_ touch: UITouch) -> CGPoint {
        guard let view else { return .zero }
        let point = touch.location(in: view)
        return CGPoint(x: point.x - view.bounds.minX, y: point.y - view.bounds.minY)
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent) {
        guard state == .possible else { return touches.forEach { ignore($0, for: event) } }
        timeout?.cancel()
        guard self.touch == nil, touches.count == 1, let touch = touches.first else { return state = .failed }
        let point = screenPosition(touch)
        if tapCount == 1, hypot(point.x - start.x, point.y - start.y) > 45 { return state = .failed }
        (self.touch, start, lastY) = (touch, point, point.y)
    }
    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent) {
        guard let touch, let view else { return }
        let point = screenPosition(touch)
        let (x, y) = (abs(point.x - start.x), abs(point.y - start.y))
        if state == .possible {
            if tapCount == 0 { if hypot(x, y) > 10 { state = .failed } } else if hypot(x, y) > 4 {
                // A scroll view would take the touch otherwise.
                state = y > x ? .began : .failed
            }
            return
        }
        if isTap {
            if hypot(x, y) < 10 { return }
            (isTap, lastY) = (false, point.y)
        }
        factor *= exp2((point.y - lastY) / max(view.bounds.height / 5, 1))
        lastY = point.y
        state = .changed
    }
    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent) {
        touch = nil
        if state != .possible { return state = .ended }
        tapCount += 1
        // Without movement it is a normal double tap, which has its own recognizer.
        if tapCount == 2 { return state = .failed }
        timeout = Task { [weak self] in
            try? await Task.sleep(for: .seconds(0.3))
            if let self, !Task.isCancelled, state == .possible { state = .failed }
        }
    }
    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent) { state = state == .possible ? .failed : .cancelled }
    override func reset() {
        timeout?.cancel()
        (tapCount, touch, factor, isTap) = (0, nil, 1, true)
    }
}

extension UIScrollView {
    /// Zooms around a point of the screen.
    func zoom(by factor: CGFloat, at point: CGPoint) {
        let (oldZoom, corner) = (zoomScale, bounds.origin)
        let newZoom = min(max(oldZoom * factor, 1), maximumZoomScale)
        zoomScale = newZoom
        func position(_ corner: CGFloat, _ point: CGFloat, _ contentLength: CGFloat, _ screenLength: CGFloat, _ start: CGFloat, _ end: CGFloat) -> CGFloat {
            min(max((corner + point) / oldZoom * newZoom - point, -start), max(contentLength + end - screenLength, -start))
        }
        contentOffset = CGPoint(x: position(corner.x, point.x, contentSize.width, bounds.width, contentInset.left, contentInset.right),
                                y: position(corner.y, point.y, contentSize.height, bounds.height, contentInset.top, contentInset.bottom))
    }
}

/// Recognizes a finger that rubs from side to side, as with an eraser.
// parity: reader.hide-page
private final class RubGesture: UIGestureRecognizer {
    var dragOffset: () -> CGFloat = { 0 }
    private(set) var area: EraseArea?
    private var tracker: RubTracker?

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent) {
        guard tracker == nil, touches.count == 1, let view else { return state = .failed }
        tracker = RubTracker(width: view.bounds.width)
        track(touches)
    }
    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent) { track(touches) }
    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent) { if state == .possible { state = .failed } }
    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent) { if state == .possible { state = .failed } }
    override func reset() { tracker = nil }

    private func track(_ touches: Set<UITouch>) {
        guard state == .possible, let touch = touches.first, let view, let tracker else { return }
        let point = touch.location(in: view)
        // The page scrolls with the finger, so the scrolled distance is added.
        guard let area = tracker.track(x: point.x - view.bounds.minX, y: point.y - view.bounds.minY + dragOffset(), time: touch.timestamp) else { return }
        self.area = area
        state = .ended
    }
}
