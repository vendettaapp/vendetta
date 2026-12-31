import SwiftUI
import UIKit
import VendettaCore

/// A page that can be zoomed, or two next to each other.
final class SpreadView: UIView, UIScrollViewDelegate {
    private let model: ReaderModel
    private let scroll = SpreadScrollView()
    private let content = UIView()
    /// From left to right.
    private let pageViews: [PageView]
    private let startsAtEnd: Bool
    private var laidOutSize = CGSize.zero
    private var layout = SpreadLayout(height: 0, doubleTapZoom: 2.5, showsHalves: false, fold: nil)
    /// Watches for the camera to change its side.
    private var cameraObservation: NSKeyValueObservation?
    /// The panels of all pages in reading order. Empty if panels aren't shown one by one.
    private var panels: [CGRect] = []
    /// The index of the panel that was shown last.
    private var panelIndex = 0
    private var isAtPanel = false
    /// The zoom to keep from the page before. Nil if every page starts without zoom.
    private var lastZoom: PageZoom?
    /// The side to start at, 0 for the left and 1 for the right.
    private var side: CGFloat = 0
    /// The horizontal position to keep during a vertical drag.
    private var lockedX: CGFloat?
    /// Called when another part of the spread is visible.
    private let visibleAreaChanged: () -> Void
    var pan: UIPanGestureRecognizer { scroll.panGestureRecognizer }

    init(_ spreadPages: [Spread.Page], model: ReaderModel, startsAtEnd: Bool, lastZoom: PageZoom?, visibleAreaChanged: @escaping () -> Void) {
        self.model = model
        self.startsAtEnd = startsAtEnd
        self.lastZoom = lastZoom
        self.visibleAreaChanged = visibleAreaChanged
        let pageViews = spreadPages.map { PageView($0.page, $0.region, model: model) }
        self.pageViews = model.mode == .rightToLeft ? pageViews.reversed() : pageViews
        super.init(frame: .zero)
        scroll.delegate = self
        scroll.shouldDrag = { [unowned self] in
            isAtPanel ? panels.indices.contains(panelIndex + panelStep(along: $0)) : !(abs($0.x) > abs($0.y) && leavesMargins)
        }
        scroll.isDirectionalLockEnabled = true
        scroll.maximumZoomScale = 4
        scroll.showsVerticalScrollIndicator = false
        scroll.showsHorizontalScrollIndicator = false
        scroll.contentInsetAdjustmentBehavior = .never
        scroll.scrollsToTop = false
        scroll.hideEdgeEffects()
        pageViews.forEach(content.addSubview)
        scroll.addSubview(content)
        addSubview(scroll)
        for pageView in pageViews {
            pageView.onSettled = { [weak self] in
                self?.updateLayout()
                self?.visibleAreaChanged()
            }
        }
    }
    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

    override func layoutSubviews() {
        super.layoutSubviews()
        guard laidOutSize != bounds.size else { return }
        updateLayout()
        // A loaded page may be visible to its end now.
        Task { [weak self] in self?.visibleAreaChanged() }
    }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        cameraObservation = CameraArea.observe(self) { [weak self] in
            guard let self, !model.options.showsBehindCamera, laidOutSize != .zero else { return }
            updateLayout()
        }
    }

    private func updateLayout() {
        let screenSize = bounds.size
        guard screenSize.width > 0 else { return }
        if lastZoom != nil { lastZoom = zoomToKeep ?? lastZoom }
        // The second page of a pair has loaded.
        let hasSameSize = laidOutSize == screenSize && !panels.isEmpty
        laidOutSize = screenSize
        scroll.zoomScale = 1
        scroll.maximumZoomScale = 4
        let options = model.options
        let originalHeight = pageViews.compactMap { $0.page.size?.height }.max().map { Double($0 / max(traitCollection.displayScale, 1)) }
        let heightRatios = pageViews.map { Double($0.heightRatio) }
        // parity: reader.wide-page
        let widePages = pageViews.contains { $0.page.widePageChoice != nil } ? .whole : options.widePages
        func layOut(_ size: CGSize) -> SpreadLayout {
            layOutSpread(heightRatios: heightRatios, originalHeight: originalHeight, frame: size.readerFrame, fit: options.pageFit(width: size.width, height: size.height), widePages: widePages)
        }
        layout = layOut(screenSize)
        scroll.frame = bounds
        if !options.showsBehindCamera {
            let width = heightRatios.reduce(0) { $0 + layout.height / max($1, 0.01) }
            let picture = CGRect(x: (screenSize.width - width) / 2, y: (screenSize.height - layout.height) / 2, width: width, height: layout.height)
            let insets = CameraArea.insets(for: picture, in: self)
            if insets != .zero {
                scroll.frame = bounds.inset(by: insets)
                layout = layOut(scroll.bounds.size)
            }
        }
        let height = layout.height
        var x: CGFloat = 0
        for pageView in pageViews {
            let width = (height / max(pageView.heightRatio, 0.01)).rounded()
            pageView.frame = CGRect(x: x, y: 0, width: width, height: height)
            x += width
        }
        content.bounds = CGRect(x: 0, y: 0, width: x, height: height)
        content.center = CGPoint(x: x / 2, y: height / 2)
        scroll.contentSize = content.bounds.size
        // When turning back, a page starts at its end.
        let isMirrored = model.mode == .rightToLeft
        side = isMirrored != startsAtEnd ? 1 : 0
        updatePanels()
        isAtPanel = false
        scrollToStart()
        if panels.isEmpty { return }
        show(panel: hasSameSize ? min(panelIndex, panels.count - 1) : startsAtEnd ? panels.count - 1 : 0, animated: false)
    }
    /// Scrolls to the start of the spread.
    private func scrollToStart() {
        if let lastZoom, panels.isEmpty { scroll.zoomScale = lastZoom.scale }
        centerContent()
        scroll.contentOffset = CGPoint(x: overflow.width * (leavesMargins ? lastZoom?.horizontalPosition ?? side : side) - scroll.contentInset.left,
                                       y: (startsAtEnd ? overflow.height : 0) - scroll.contentInset.top)
        updateResolution()
    }
    /// The size of the part that doesn't fit on the screen.
    private var overflow: CGSize {
        CGSize(width: max(scroll.contentSize.width - scroll.bounds.width, 0), height: max(scroll.contentSize.height - scroll.bounds.height, 0))
    }
    // parity: reader.keep-zoom
    /// Whether only the margins are off the screen. They stay hidden then.
    private var leavesMargins: Bool { lastZoom != nil && isZoomed && isOnlyMarginHidden(width: scroll.contentSize.width, screenWidth: scroll.bounds.width) }
    /// The current zoom, to keep it for the next page. Nil while a panel is shown.
    var zoomToKeep: PageZoom? {
        if isAtPanel || laidOutSize == .zero { return nil }
        return PageZoom(scale: scroll.zoomScale, horizontalPosition: leavesMargins ? min(max(scroll.contentOffset.x / overflow.width, 0), 1) : 0.5)
    }
    // parity: reader.panels
    private func updatePanels() {
        let placedPages = pageViews.map { PlacedPage(region: $0.region, left: $0.frame.minX, width: $0.frame.width, panels: $0.page.panels) }
        panels = spreadPanels(pages: placedPages, height: content.bounds.height, screenWidth: scroll.bounds.width, screenHeight: scroll.bounds.height,
                              isRightToLeft: model.mode == .rightToLeft)
            .map { CGRect(x: $0.left, y: $0.top, width: $0.right - $0.left, height: $0.bottom - $0.top) }
    }
    private func show(panel index: Int, animated: Bool) {
        (panelIndex, isAtPanel) = (index, true)
        scroll.maximumZoomScale = 6
        scroll.zoom(to: panels[index], animated: animated)
        if !animated { updateResolution() }
    }
    private func centerContent() {
        let (screenSize, contentSize) = (scroll.bounds.size, scroll.contentSize)
        let (x, y) = (max((screenSize.width - contentSize.width) / 2, 0), max((screenSize.height - contentSize.height) / 2, 0))
        scroll.contentInset = UIEdgeInsets(top: y, left: x, bottom: y, right: x)
    }
    func viewForZooming(in scrollView: UIScrollView) -> UIView? { content }
    func scrollViewDidScroll(_ scrollView: UIScrollView) {
        if scroll.isZooming || pan.numberOfTouches > 1 || !(scroll.isDragging || scroll.isDecelerating) || !leavesMargins {
            lockedX = nil
        } else {
            let x = lockedX ?? scroll.contentOffset.x
            lockedX = x
            if scroll.contentOffset.x != x { scroll.contentOffset.x = x }
        }
        if isAtEnd { visibleAreaChanged() }
    }
    func scrollViewDidZoom(_ scrollView: UIScrollView) {
        centerContent()
        if scroll.zoomScale <= 1 { updateResolution() }
    }
    func scrollViewDidEndZooming(_ scrollView: UIScrollView, with view: UIView?, atScale scale: CGFloat) {
        pageViews.forEach { $0.isMagnified = false }
        updateResolution()
    }
    private func updateResolution() { pageViews.forEach { $0.zoomChanged(to: scroll.zoomScale) } }

    /// Whether the end of the spread is visible, with a tolerance of a few points.
    var isAtEnd: Bool {
        let (offset, screenSize, contentSize) = (scroll.contentOffset, scroll.bounds.size, scroll.contentSize)
        guard laidOutSize != .zero, contentSize.width > 0, contentSize.height > 0 else { return false }
        if isAtPanel { return panelIndex == panels.count - 1 }
        let leavesMargins = leavesMargins
        return isEndVisible(isRightToLeft: model.mode == .rightToLeft, left: leavesMargins ? 0 : (offset.x - 8) / contentSize.width, right: leavesMargins ? 1 : (offset.x + screenSize.width + 8) / contentSize.width,
                        bottom: (offset.y + screenSize.height + 8) / contentSize.height)
    }
    var isAtTop: Bool { (scroll.zoomScale < 1.01 || leavesMargins) && scroll.contentOffset.y <= -scroll.contentInset.top + 1 }
    var isZoomed: Bool { scroll.zoomScale > 1.01 && !isAtPanel }
    func resetZoom(_ lastZoom: PageZoom?) {
        self.lastZoom = lastZoom
        if laidOutSize == .zero { return }
        if !panels.isEmpty { return show(panel: panelIndex, animated: false) }
        guard let lastZoom else { return scroll.zoomScale = 1 }
        if abs(scroll.zoomScale - lastZoom.scale) > 0.001 { scrollToStart() } else if leavesMargins { scroll.contentOffset.x = overflow.width * lastZoom.horizontalPosition }
    }
    private func panelStep(along drag: CGPoint) -> Int { Int(panelStepForDrag(x: drag.x, y: drag.y, isRightToLeft: model.mode == .rightToLeft)) }
    /// A drag moves to the next panel.
    func scrollViewWillBeginDragging(_ scrollView: UIScrollView) {
        guard isAtPanel, pan.numberOfTouches < 2 else { return }
        let next = panelIndex + panelStep(along: pan.velocity(in: self))
        pan.isEnabled = false
        pan.isEnabled = true
        guard panels.indices.contains(next) else { return }
        show(panel: next, animated: !UIAccessibility.isReduceMotionEnabled)
        visibleAreaChanged()
    }
    private var showsHalf: Bool { layout.showsHalves && scroll.zoomScale < 1.01 }
    /// A page that is shown in halves never stops between them.
    func scrollViewWillEndDragging(_ scrollView: UIScrollView, withVelocity velocity: CGPoint, targetContentOffset: UnsafeMutablePointer<CGPoint>) {
        guard showsHalf else { return }
        let end = max(scroll.contentSize.width - scroll.bounds.width, 0)
        let isAtEnd = abs(velocity.x) > 0.2 ? velocity.x > 0 : scroll.contentOffset.x > end / 2
        targetContentOffset.pointee.x = isAtEnd ? end : 0
    }
    /// A pinch leaves the panel.
    func scrollViewWillBeginZooming(_ scrollView: UIScrollView, with view: UIView?) {
        pageViews.forEach { $0.isMagnified = true }
        if [.began, .changed].contains(scroll.pinchGestureRecognizer?.state) { isAtPanel = false }
    }

    /// Scrolls within the spread. Returns false if it has no more to show in that direction.
    func advance(_ step: Int, isMirrored: Bool, animated: Bool) -> Bool {
        if !panels.isEmpty {
            // Returns to the last panel first if the user zoomed away from it.
            let next = isAtPanel ? panelIndex + step : panelIndex
            guard panels.indices.contains(next) else { return false }
            show(panel: next, animated: animated)
            visibleAreaChanged()
            return true
        }
        let (screenSize, offset, contentSize) = (scroll.bounds.size, scroll.contentOffset, scroll.contentSize)
        let viewport = SpreadViewport(scrollX: offset.x, scrollY: offset.y, width: contentSize.width, height: contentSize.height, screenWidth: screenSize.width, screenHeight: screenSize.height, showsHalf: showsHalf, keepsMarginsHidden: leavesMargins)
        guard let next = nextScrollPosition(viewport: viewport, step: Int32(step), isRightToLeft: isMirrored) else { return false }
        scroll.setContentOffset(CGPoint(x: next.x, y: next.y), animated: animated)
        return true
    }

    func page(at point: CGPoint) -> ReaderPage? {
        (pageViews.first { $0.bounds.contains($0.convert(point, from: self)) } ?? pageViews.first)?.page
    }

    /// The page and the part of it at an area of the screen. `y` counts from the top of the page.
    func mapArea(_ area: EraseArea) -> (ReaderPage, PageRegion, EraseArea)? {
        let corner = scroll.frame.origin
        let (from, to) = (area.left - corner.x + scroll.contentOffset.x, area.right - corner.x + scroll.contentOffset.x)
        let scale = scroll.zoomScale
        let middle = (from + to) / 2 / scale
        guard let pageView = pageViews.first(where: { $0.frame.minX...$0.frame.maxX ~= middle }) ?? pageViews.first, pageView.page.isLoaded else { return nil }
        func horizontal(_ x: Double) -> Double { Double((x / scale - pageView.frame.minX) / max(pageView.frame.width, 1)) }
        func vertical(_ y: Double) -> Double { Double(((y - corner.y) / scale - pageView.frame.minY) / max(pageView.frame.height, 1)) }
        return (pageView.page, pageView.region, EraseArea(left: horizontal(from), top: vertical(area.top), right: horizontal(to), bottom: vertical(area.bottom)))
    }

    func zoom(by factor: CGFloat, at point: CGPoint) {
        isAtPanel = false
        scroll.zoom(by: factor, at: CGPoint(x: point.x - scroll.frame.minX, y: point.y - scroll.frame.minY))
        updateResolution()
    }
    func toggleZoom(_ gesture: UIGestureRecognizer) {
        if scroll.zoomScale > 1.01 {
            isAtPanel = false
            return scroll.setZoomScale(1, animated: true)
        }
        let point = gesture.location(in: content)
        if !panels.isEmpty { return show(panel: panels.firstIndex { $0.contains(point) } ?? panelIndex, animated: true) }
        let (width, height) = (scroll.bounds.width / layout.doubleTapZoom, scroll.bounds.height / layout.doubleTapZoom)
        scroll.zoom(to: CGRect(x: point.x - width / 2, y: point.y - height / 2, width: width, height: height), animated: true)
    }
}

private final class SpreadScrollView: UIScrollView {
    /// Whether a drag with this velocity should scroll the page instead of turning it.
    var shouldDrag: (CGPoint) -> Bool = { _ in true }
    override func gestureRecognizerShouldBegin(_ gesture: UIGestureRecognizer) -> Bool {
        if gesture === panGestureRecognizer, panGestureRecognizer.numberOfTouches < 2, !shouldDrag(panGestureRecognizer.velocity(in: self)) { return false }
        return super.gestureRecognizerShouldBegin(gesture)
    }
}
