import SwiftUI
import UIKit
import VendettaCore

struct LongStripReader: UIViewRepresentable {
    let model: ReaderModel
    func makeUIView(context: Context) -> LongStripFrame { LongStripFrame(model: model) }
    func updateUIView(_ view: LongStripFrame, context: Context) {}
}

/// Keeps the strip clear of the camera, on the side where it would cover the pages.
// parity: reader.camera
final class LongStripFrame: UIView {
    private let model: ReaderModel
    private let strip: LongStripView
    private var cameraObservation: NSKeyValueObservation?

    init(model: ReaderModel) {
        (self.model, strip) = (model, LongStripView(model: model))
        super.init(frame: .zero)
        addSubview(strip)
    }
    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        cameraObservation = CameraArea.observe(self) { [weak self] in self?.setNeedsLayout() }
    }
    override func layoutSubviews() {
        super.layoutSubviews()
        let picture = bounds.insetBy(dx: (bounds.width - strip.pageWidth(in: bounds.size)) / 2, dy: 0)
        strip.frame = bounds.inset(by: model.options.showsBehindCamera ? .zero : CameraArea.insets(for: picture, in: self))
    }
}

/// Shows the chapters below each other in one long strip.
/// The layout is done here, so that the position stays when a page above gets its real height.
// parity: reader.zoom
final class LongStripView: UIScrollView, UIScrollViewDelegate, ReaderViewer {
    private enum LongStripRow: Hashable {
        case page(ReaderPage)
        case transition(ReaderTransition)
    }

    private let model: ReaderModel
    private let content = UIView()
    private var rows: [LongStripRow] = []
    /// The top of each row, and the end of the last one.
    private var tops: [CGFloat] = [0]
    private var views: [LongStripRow: UIView] = [:]
    /// The regions of the pages that are split or rotated.
    private var regions: [ReaderPage: PageRegion] = [:]
    private var renderedOptions: ReaderOptions
    private var options: ReaderOptions { model.options }
    private var laidOutSize = CGSize.zero
    private var laidOutPageWidth: CGFloat = 0
    private var needsReload = true
    private var needsLayoutOfRows = false
    /// Whether a scroll comes from the layout. It doesn't count as reading then.
    private var isLayingOut = false
    private var isScrollingUp = false
    private var lastTop: CGFloat = 0
    /// The position to keep until the user scrolls, as pages above it may still change their height.
    private var pendingPosition: (page: ReaderPage, offset: Double)?
    /// The end of a scroll that a tap started.
    private var scrollTarget: CGFloat?
    private var displayLink: CADisplayLink?
    private var scrollRemainder: CGFloat = 0
    /// Whether a double tap started the zoom. Unlike a pinch it never changes the margins.
    private var isDoubleTapZooming = false
    /// Whether two fingers are pinching. New layouts wait until they let go.
    private var isPinching = false
    private var taps: ReaderTaps?

    init(model: ReaderModel) {
        (self.model, renderedOptions) = (model, model.options.pageLayoutOptions())
        super.init(frame: .zero)
        delegate = self
        maximumZoomScale = 3
        // A pinch stops at the largest margin, without a bounce.
        bouncesZoom = false
        contentInsetAdjustmentBehavior = .never
        // An indicator would jump whenever a page or a chapter loads.
        showsVerticalScrollIndicator = false
        showsHorizontalScrollIndicator = false
        isDirectionalLockEnabled = true
        hideEdgeEffects()
        addSubview(content)
        taps = ReaderTaps(self, model: model, isMoving: { [unowned self] in isDecelerating }, page: { [unowned self] in page(at: $0) }, dragOffset: { [unowned self] in bounds.minY },
                          onErase: { [unowned self] in erase($0) }, zoomBy: { [unowned self] in
            pendingPosition = nil
            zoom(by: $0, at: $1)
            updateResolution()
        }) { [unowned self] in
            toggleZoom($0)
        }
        model.viewer = self
        if model.current.pages.indices.contains(model.page) { pendingPosition = (model.current.pages[model.page], model.offset) }
    }
    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

    private var pageWidth: CGFloat { pageWidth(in: bounds.size) }
    func pageWidth(in size: CGSize) -> CGFloat {
        let margin = longStripMargin(padding: options.sidePadding, usage: options.sidePaddingUsage, isLandscape: size.width > size.height)
        return (longStripWidth(width: size.width, height: size.height, pointSize: 1) * (1 - 2 * margin)).rounded()
    }
    private var gap: CGFloat { model.mode == .longStripWithGaps ? options.longStripGap : 0 }
    /// `estimate` is the height ratio for pages of unknown size.
    private func height(_ row: LongStripRow, estimate: CGFloat) -> CGFloat {
        switch row {
        case .page(let page): ((page.heightRatio(regions[page] ?? .whole) ?? estimate) * pageWidth).rounded() + gap
        case .transition(let transition):
            switch transition.shows {
            case .card: 420
            case .line: 56
            }
        }
    }

    // MARK: Layout

    override func layoutSubviews() {
        super.layoutSubviews()
        guard bounds.width > 0 else { return }
        if isPinching, laidOutSize == bounds.size {
            updateVisibleRows()
            return
        }
        if laidOutSize != bounds.size || needsReload {
            let isRotated = laidOutSize != bounds.size
            // The same point stays in the middle when the screen rotates.
            if isRotated, laidOutSize != .zero, pendingPosition == nil, case .page(let page)? = rowInMiddle(of: laidOutSize.height)?.row {
                pendingPosition = (page, rowInMiddle(of: laidOutSize.height)?.offset ?? 0)
            }
            if isRotated { setZoomScale(1, animated: false) }
            laidOutSize = bounds.size
            reloadRows()
        } else if needsLayoutOfRows {
            layOutRows()
        }
        updateVisibleRows()
    }

    func pageSizeChanged(_ page: ReaderPage) {
        needsLayoutOfRows = true
        setNeedsLayout()
    }

    func reload() {
        needsReload = true
        setNeedsLayout()
        // The space for the camera depends on the width of the pages.
        superview?.setNeedsLayout()
    }

    private func reloadRows() {
        needsReload = false
        // Asks the model to load again, as there may be new pages.
        visiblePages = []
        let newOptions = options.pageLayoutOptions()
        // A new width or gap only moves the pages. If they were rendered again, the screen would be black for a moment.
        (renderedOptions.sidePadding, renderedOptions.sidePaddingUsage, renderedOptions.longStripGap) = (newOptions.sidePadding, newOptions.sidePaddingUsage, newOptions.longStripGap)
        if renderedOptions != newOptions {
            renderedOptions = newOptions
            views.values.forEach { $0.removeFromSuperview() }
            views = [:]
        }
        let rows = model.parts.flatMap { part -> [LongStripRow] in
            switch part {
            case .pages(let chapter): model.openChapters[Int(chapter)].pages.map { .page($0) }
            case .transition(let transition): [.transition(transition)]
            }
        }
        // The height of the pages changes with their width, so the position is kept as a part of the page.
        if pageWidth != laidOutPageWidth, pendingPosition == nil, !self.rows.isEmpty { pendingPosition = pageInMiddle() }
        laidOutPageWidth = pageWidth
        layOutRows(rows)
        updateSideInsets()
    }

    /// Computes the position of all rows and keeps the visible part in place.
    private func layOutRows(_ newRows: [LongStripRow]? = nil) {
        isLayingOut = true
        needsLayoutOfRows = false
        defer { isLayingOut = false }
        let oldOffset = bounds.minY
        let top = oldOffset / zoomScale
        let (oldRows, oldTops) = (rows, tops)
        let index = max((tops.firstIndex { $0 > top } ?? tops.count) - 1, 0)
        let anchor = rows.indices.contains(index) ? (row: rows[index], fromTop: top - tops[index], toBottom: tops[index + 1] - top) : nil

        if let newRows { rows = newRows }
        regions = model.regionsInLongStrip()
        for case (.page(let page), let view as PageView) in views where view.region != regions[page] ?? .whole {
            view.removeFromSuperview()
            views[.page(page)] = nil
        }
        tops = [0]
        // Pages of a chapter often have the same size.
        var estimate = ReaderPage.defaultHeightRatio
        for row in rows {
            if case .page(let page) = row, let heightRatio = page.heightRatio(regions[page] ?? .whole) { estimate = heightRatio }
            tops.append(tops[tops.count - 1] + height(row, estimate: estimate))
        }
        let size = CGSize(width: bounds.width, height: max(tops[rows.count], 1))
        let zoomedSize = CGSize(width: size.width * zoomScale, height: size.height * zoomScale)
        content.bounds = CGRect(origin: .zero, size: size)
        content.center = CGPoint(x: size.width * zoomScale / 2, y: size.height * zoomScale / 2)
        if contentSize != zoomedSize { contentSize = zoomedSize }
        for (row, view) in views {
            if let index = rows.firstIndex(of: row) { view.frame = frame(index) } else {
                view.removeFromSuperview()
                views[row] = nil
            }
        }

        if let pendingPosition, let index = rows.firstIndex(of: .page(pendingPosition.page)) {
            scroll(toRow: index, offset: pendingPosition.offset)
        } else if let anchor {
            var y = top
            if let index = self.index(of: anchor.row) {
                // When scrolling down, a new page grows downwards. When scrolling up, it grows upwards.
                let isSameHeight = abs(tops[index + 1] - tops[index] - anchor.fromTop - anchor.toBottom) < 1
                y = isSameHeight || !isScrollingUp ? tops[index] + anchor.fromTop : tops[index + 1] - anchor.toBottom
            } else if let nextIndex = oldRows.indices.dropFirst(index + 1).first(where: { self.index(of: oldRows[$0]) != nil }) {
                // The transition was removed, so the row after it stays in place.
                y = tops[self.index(of: oldRows[nextIndex])!] - (oldTops[nextIndex] - top)
            }
            let limit = max(contentSize.height - bounds.height, 0)
            // Unlike contentOffset, this doesn't stop a running scroll.
            if abs(y - top) * zoomScale > 0.5 { bounds.origin.y = min(max(y * zoomScale, 0), limit) }
            // A running scroll has to end at the same point of the page.
            if let scrollTarget, abs(bounds.minY - oldOffset) > 1 {
                let newTarget = min(max(scrollTarget + bounds.minY - oldOffset, 0), limit)
                self.scrollTarget = newTarget
                setContentOffset(CGPoint(x: contentOffset.x, y: newTarget), animated: true)
            }
        }
        lastTop = bounds.minY
    }

    private func index(of row: LongStripRow) -> Int? {
        if let index = rows.firstIndex(of: row) { return index }
        guard case .transition(let transition) = row else { return nil }
        return transition.index(in: rows) { if case .transition(let other) = $0 { other } else { nil } }
    }

    private func frame(_ index: Int) -> CGRect {
        // Between two pixels a page would be blurred.
        func rounded(_ value: CGFloat) -> CGFloat { (value * traitCollection.displayScale).rounded() / max(traitCollection.displayScale, 1) }
        let top = rounded(tops[index])
        if case .transition = rows[index] { return CGRect(x: 0, y: top, width: bounds.width, height: rounded(tops[index + 1]) - top) }
        return CGRect(x: rounded((bounds.width - pageWidth) / 2), y: top, width: pageWidth, height: rounded(tops[index + 1] - gap) - top)
    }

    /// With `offset` 0 the top of the row is at the top of the screen. Otherwise that part of the row is in the middle.
    private func scroll(toRow index: Int, offset: Double) {
        let y = offset > 0 ? (tops[index] + (tops[index + 1] - tops[index]) * offset) * zoomScale - bounds.height / 2 : tops[index] * zoomScale
        contentOffset = CGPoint(x: contentOffset.x, y: min(max(y, 0), max(contentSize.height - bounds.height, 0)))
    }

    private func updateVisibleRows() {
        guard !rows.isEmpty else { return }
        let (top, bottom) = (bounds.minY / zoomScale, bounds.maxY / zoomScale)
        let margin = laidOutSize.height
        let first = max((tops.firstIndex { $0 > top - margin } ?? 1) - 1, 0)
        let last = min((tops.firstIndex { $0 >= bottom + margin } ?? rows.count) - 1, rows.count - 1)
        guard first <= last else { return }
        let rowsNearScreen = Set(rows[first...last])
        for (row, view) in views where !rowsNearScreen.contains(row) {
            view.removeFromSuperview()
            views[row] = nil
        }
        for index in first...last where views[rows[index]] == nil {
            let row = rows[index]
            let view: UIView
            switch row {
            case .transition(let transition): view = TransitionView(transition, model: model)
            case .page(let page):
                let pageView = PageView(page, regions[page] ?? .whole, model: model)
                pageView.onSettled = { [weak self] in self?.setNeedsLayout() }
                view = pageView
            }
            view.frame = frame(index)
            content.addSubview(view)
            views[row] = view
        }

        for index in first...last {
            guard let view = views[rows[index]] as? PageView else { continue }
            view.visibleMiddleOffset = visibleMiddleOffset(top: tops[index] - top, bottom: tops[index + 1] - gap - top, height: bottom - top, room: 48)
        }
        var newVisiblePages: [ReaderPage] = []
        for index in first...last where tops[index + 1] > top + 1 && tops[index] < bottom - 1 {
            switch rows[index] {
            case .transition(let transition): model.transitionShown(transition)
            case .page(let page):
                newVisiblePages.append(page)
                // A page counts as seen once it is loaded or missing, and its end was visible.
                if page.isSettled, bottom >= tops[index + 1] - gap - 8 { model.pageEndSeen(page) }
            }
        }
        if newVisiblePages != visiblePages, !newVisiblePages.isEmpty {
            visiblePages = newVisiblePages
            model.loadAround(visiblePages)
            if !isZooming { updateResolution() }
        }
    }
    private func updateResolution() {
        for case (.page(let page), let view as PageView) in views { view.zoomChanged(to: visiblePages.contains(page) ? zoomScale : 1) }
    }
    private var visiblePages: [ReaderPage] = []

    // MARK: Moving

    private func rowInMiddle(of height: CGFloat) -> (row: LongStripRow, offset: Double)? {
        guard !rows.isEmpty else { return nil }
        let y = (bounds.minY + height / 2) / zoomScale
        let index = min(max((tops.firstIndex { $0 > y } ?? tops.count) - 1, 0), rows.count - 1)
        return (rows[index], min(max((y - tops[index]) / max(tops[index + 1] - tops[index], 1), 0), 1))
    }

    /// The page in the middle of the screen. For a transition it is the end of the page before it.
    private func pageInMiddle() -> (page: ReaderPage, offset: Double)? {
        guard let (row, offset) = rowInMiddle(of: bounds.height) else { return nil }
        if case .page(let page) = row { return (page, offset) }
        guard let index = rows.firstIndex(of: row), index > 0, case .page(let page) = rows[index - 1] else { return nil }
        return (page, 1)
    }

    func scrollViewDidScroll(_ scrollView: UIScrollView) {
        guard !isLayingOut, !isZooming, laidOutSize != .zero, !needsReload else { return }
        if bounds.minY != lastTop { isScrollingUp = bounds.minY < lastTop }
        lastTop = bounds.minY
        // The first layout and the slider report their position themselves.
        if pendingPosition != nil, !isTracking, !isDecelerating, scrollTarget == nil, displayLink == nil { return }
        pendingPosition = nil
        switch rowInMiddle(of: bounds.height) {
        case (.page(let page), let offset)?: model.pageReached(page, offset: offset)
        case (.transition(let transition), _)?: model.transitionReached(transition)
        case nil: break
        }
    }
    func scrollViewWillBeginDragging(_ scrollView: UIScrollView) {
        scrollTarget = nil
        pendingPosition = nil
        model.userMovedPages()
    }
    // parity: reader.stop-at-breaks
    func scrollViewWillEndDragging(_ scrollView: UIScrollView, withVelocity velocity: CGPoint, targetContentOffset: UnsafeMutablePointer<CGPoint>) {
        guard options.stopsAtTransitions, velocity.y > 0 else { return }
        let transitions = rows.indices.compactMap { index in if case .transition = rows[index] { LongStripTransition(top: tops[index], bottom: tops[index + 1]) } else { nil } }
        let stop = snapToTransition(transitions: transitions, from: contentOffset.y / zoomScale, to: targetContentOffset.pointee.y / zoomScale, height: bounds.height / zoomScale)
        targetContentOffset.pointee.y = CGFloat(stop) * zoomScale
    }
    // parity: reader.pinch-width
    func scrollViewWillBeginZooming(_ scrollView: UIScrollView, with view: UIView?) {
        pendingPosition = nil
        for case let view as PageView in views.values { view.isMagnified = true }
        // A pinch that starts zoomed in stops at the normal width.
        isPinching = [.began, .changed].contains(pinchGestureRecognizer?.state)
        // parity: reader.disable-zoom-out
        minimumZoomScale = !isZoomed && !options.disablesZoomOut ? minLongStripPinchScale(padding: options.sidePadding, usage: options.sidePaddingUsage, isLandscape: bounds.width > bounds.height) : 1
    }
    func scrollViewDidZoom(_ scrollView: UIScrollView) { updateSideInsets() }
    /// Pages narrower than the screen stay in the middle, as with other margins. Wider ones can be moved up to their
    /// sides, but not into the margins.
    private func updateSideInsets() {
        let width = bounds.width * zoomScale
        let side = min((bounds.width - pageWidth) / 2 * zoomScale, (width - bounds.width) / 2)
        (contentInset.left, contentInset.right) = (-side, -side)
        bounds.origin.x = min(max(bounds.origin.x, side), width - bounds.width - side)
    }
    func scrollViewDidEndZooming(_ scrollView: UIScrollView, with view: UIView?, atScale scale: CGFloat) {
        isPinching = false
        for case let view as PageView in views.values { view.isMagnified = false }
        setNeedsLayout()
        updateResolution()
        guard !isDoubleTapZooming else { return isDoubleTapZooming = false }
        let model = model
        let notice = scale == 1 ? nil : model.app.core.showErrors { try $0.pinchLongStrip(scope: model.scope, scale: scale, isLandscape: bounds.width > bounds.height) } ?? nil
        let position = pageInMiddle()
        minimumZoomScale = 1
        if let notice {
            model.showNotice(notice)
            AppSettings.shared.reload()
            // Otherwise a finger that stays down would continue to scroll from its position with the old margins.
            panGestureRecognizer.isEnabled = false
            panGestureRecognizer.isEnabled = true
            // These changes don't count as scrolling, which would drop the position.
            isLayingOut = true
            setContentOffset(contentOffset, animated: false)
            setZoomScale(1, animated: false)
            isLayingOut = false
            pendingPosition = position
            reload()
            layoutIfNeeded()
            if let position { model.pageReached(position.page, offset: position.offset) }
        } else if scale < 1 { setZoomScale(1, animated: true) }
    }
    override func accessibilityScroll(_ direction: UIAccessibilityScrollDirection) -> Bool {
        pendingPosition = nil
        return super.accessibilityScroll(direction)
    }
    func scrollViewDidEndScrollingAnimation(_ scrollView: UIScrollView) { scrollTarget = nil }
    func scrollViewShouldScrollToTop(_ scrollView: UIScrollView) -> Bool {
        pendingPosition = nil
        return true
    }
    func viewForZooming(in scrollView: UIScrollView) -> UIView? { content }

    func go(to page: ReaderPage, offset: Double) {
        guard laidOutSize != .zero else { return pendingPosition = (page, offset) }
        if needsReload { reloadRows() }
        guard let index = rows.firstIndex(of: .page(page)) else { return }
        // Stops a running scroll.
        setContentOffset(contentOffset, animated: false)
        scrollTarget = nil
        pendingPosition = (page, offset)
        isLayingOut = true
        scroll(toRow: index, offset: offset)
        isLayingOut = false
        lastTop = bounds.minY
        model.pageReached(page, offset: offset)
        updateVisibleRows()
    }

    var isZoomed: Bool { zoomScale > 1.01 }
    var size: CGSize { bounds.size }
    func turn(_ step: Int) {
        pendingPosition = nil
        let limit = max(contentSize.height - bounds.height, 0)
        let start = scrollTarget ?? contentOffset.y
        let newOffset = min(max(start + CGFloat(step) * scrollDistance(from: start / zoomScale, isForward: step > 0) * zoomScale, 0), limit)
        guard abs(newOffset - contentOffset.y) > 1 else { return }
        let isAnimated = options.animatesTurns && !UIAccessibility.isReduceMotionEnabled
        scrollTarget = isAnimated ? newOffset : nil
        setContentOffset(CGPoint(x: contentOffset.x, y: newOffset), animated: isAnimated)
    }

    // parity: reader.stop-at-panels
    /// The distance that a tap scrolls from `top`, without zoom.
    private func scrollDistance(from top: CGFloat, isForward: Bool) -> CGFloat {
        let height = bounds.height / zoomScale
        let nearbyRows = rows.indices.filter { tops[$0 + 1] > top - height * 2 && tops[$0] < top + height * 3 }
        let items = nearbyRows.map { index in
            let (from, to) = (Double(tops[index] - top), Double(tops[index + 1] - top))
            return switch rows[index] {
            case .page(let page): LongStripItem(top: from, bottom: to - Double(gap), gaps: regions[page] == nil ? page.gaps : [])
            case .transition: LongStripItem(top: from, bottom: to, gaps: [])
            }
        }
        return longStripScrollDistance(items: items, height: height, isForward: isForward, tap: options.longStripTap)
    }

    func redraw(_ page: ReaderPage) {
        views.removeValue(forKey: .page(page))?.removeFromSuperview()
        layOutRows()
        updateVisibleRows()
    }

    func adjacentPages(_ page: ReaderPage) -> (pages: [ReaderPage], isStacked: Bool) {
        let pages = model.chapter(page.chapter)?.pages ?? []
        guard let index = pages.firstIndex(of: page) else { return ([page], true) }
        return (Array(pages[max(index - 1, 0)...min(index + 1, pages.count - 1)]), true)
    }

    func setAutomatic(_ isOn: Bool) {
        displayLink?.invalidate()
        displayLink = nil
        guard isOn else { return }
        pendingPosition = nil
        displayLink = CADisplayLink(target: self, selector: #selector(scrollStep))
        displayLink?.add(to: .main, forMode: .common)
    }
    @objc private func scrollStep(_ displayLink: CADisplayLink) {
        guard !isTracking, !isDecelerating, scrollTarget == nil else { return }
        let limit = contentSize.height - bounds.height
        if contentOffset.y >= limit - 1 {
            // The next chapter may still be loading.
            if model.openChapters.last?.isLoading == false { model.isAutomatic = false }
            return
        }
        // Waits for pages that are still loading.
        if case .page(let page)? = rowInMiddle(of: bounds.height)?.row, !page.isSettled { return }
        // The offset is in whole pixels, so the rest is added to the next step.
        scrollRemainder += options.automaticScrollSpeed * (displayLink.targetTimestamp - displayLink.timestamp)
        let scale = traitCollection.displayScale
        let step = (scrollRemainder * scale).rounded(.down) / scale
        scrollRemainder -= step
        if step > 0 { contentOffset.y = min(contentOffset.y + step, limit) }
    }
    override func didMoveToWindow() {
        super.didMoveToWindow()
        setAutomatic(window != nil && model.isRunning)
    }

    private func page(at point: CGPoint) -> ReaderPage? {
        let y = point.y / zoomScale
        guard let index = tops.firstIndex(where: { $0 > y }), index > 0, case .page(let page) = rows[index - 1] else { return nil }
        return page
    }

    private func erase(_ area: EraseArea) {
        // Stops the scroll that the finger started.
        panGestureRecognizer.isEnabled = false
        panGestureRecognizer.isEnabled = true
        guard let page = page(at: CGPoint(x: 0, y: (area.top + area.bottom) / 2)), page.isLoaded, let index = rows.firstIndex(of: .page(page)) else { return }
        let frame = frame(index)
        func horizontal(_ x: Double) -> Double { Double(((bounds.minX + x) / zoomScale - frame.minX) / max(frame.width, 1)) }
        func vertical(_ y: Double) -> Double { Double((y / zoomScale - frame.minY) / max(frame.height, 1)) }
        model.pageRubbed(page, regions[page] ?? .whole, EraseArea(left: horizontal(area.left), top: vertical(area.top), right: horizontal(area.right), bottom: vertical(area.bottom)))
    }

    private func toggleZoom(_ gesture: UIGestureRecognizer) {
        if isZoomed { return setZoomScale(1, animated: true) }
        let newZoom = doubleTapZoom(pageWidth: pageWidth, width: bounds.width, height: bounds.height, isLongStrip: true)
        let (point, size) = (gesture.location(in: content), CGSize(width: bounds.width / newZoom, height: bounds.height / newZoom))
        // The zoom stays off the empty margins.
        let side = min((bounds.width - pageWidth) / 2, (bounds.width - size.width) / 2)
        isDoubleTapZooming = true
        zoom(to: CGRect(x: min(max(point.x - size.width / 2, side), bounds.width - size.width - side), y: point.y - size.height / 2, width: size.width, height: size.height), animated: true)
    }
}
