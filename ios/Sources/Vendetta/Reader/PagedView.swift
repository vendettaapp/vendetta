import SwiftUI
import UIKit
import VendettaCore

struct PagedReader: UIViewRepresentable {
    let model: ReaderModel
    func makeUIView(context: Context) -> PagedView { PagedView(model: model) }
    func updateUIView(_ view: PagedView, context: Context) {}
}

/// Shows one spread at a time, side by side or below each other.
// parity: reader.spreads
final class PagedView: UIView, ReaderViewer, UIScrollViewDelegate, UIGestureRecognizerDelegate {
    private let model: ReaderModel
    private let mode: ReaderMode
    private let scroll = UIScrollView()
    private var spreads: [Spread] = []
    private var index = 0
    private var views: [Int: UIView] = [:]
    private var renderedOptions: ReaderOptions
    private var options: ReaderOptions { model.options }
    private var needsReload = false
    private var isTurningPage = false
    private var hasPageTurnEffect = false
    private var isGoingBack = false
    /// The page that the user turned to. Turning the device can put another one before it, and turning it back leads here again.
    private var keptPage: ReaderPage?
    /// The index of the spread that a finger touched last.
    private var touchedIndex: Int?
    private var laidOutSize = CGSize.zero
    private var taps: ReaderTaps?
    private let pullToClose = UIPanGestureRecognizer()
    private var automaticTurn: Task<Void, Never>?
    private var lastZoom = PageZoom(scale: 1, horizontalPosition: 0.5)
    private static let gap: CGFloat = 16

    init(model: ReaderModel) {
        (self.model, mode, renderedOptions) = (model, model.mode, model.options.pageLayoutOptions())
        super.init(frame: .zero)
        clipsToBounds = true
        scroll.isPagingEnabled = true
        scroll.delegate = self
        scroll.showsHorizontalScrollIndicator = false
        scroll.showsVerticalScrollIndicator = false
        scroll.contentInsetAdjustmentBehavior = .never
        scroll.scrollsToTop = false
        scroll.hideEdgeEffects()
        addSubview(scroll)
        taps = ReaderTaps(self, model: model, isMoving: { false }, page: { [unowned self] in page(at: $0) }, dragOffset: { [unowned self] in (views[touchedSpread] as? SpreadView)?.pan.view.map(\.bounds.minY) ?? 0 },
                          onErase: { [unowned self] in erase($0) }, zoomBy: { [unowned self] in (views[index] as? SpreadView)?.zoom(by: $0, at: $1) }) { [unowned self] in
            (views[index] as? SpreadView)?.toggleZoom($0)
        }
        pullToClose.addTarget(self, action: #selector(pullChanged))
        pullToClose.delegate = self
        addGestureRecognizer(pullToClose)
        scroll.panGestureRecognizer.require(toFail: pullToClose)
        model.viewer = self
    }
    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

    private var isVertical: Bool { mode == .vertical }
    private var isMirrored: Bool { mode == .rightToLeft }
    private var stride: CGFloat { (isVertical ? bounds.height : bounds.width) + Self.gap }
    private var isMoving: Bool { scroll.isDragging || scroll.isDecelerating || isTurningPage }
    private func offset(of index: Int) -> CGPoint {
        let along = CGFloat(isMirrored ? spreads.count - 1 - index : index) * stride
        return isVertical ? CGPoint(x: 0, y: along) : CGPoint(x: along, y: 0)
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        guard bounds.width > 0 else { return }
        if laidOutSize != bounds.size {
            let isFirst = laidOutSize == .zero
            laidOutSize = bounds.size
            var frame = bounds
            if isVertical { frame.size.height += Self.gap } else { frame.size.width += Self.gap }
            scroll.frame = frame
            isTurningPage = false
            reloadSpreads(isFirst: isFirst)
        } else if needsReload, !isMoving {
            reloadSpreads()
        }
    }

    func reload() {
        needsReload = true
        setNeedsLayout()
    }

    /// The index of the same page or transition in the new spreads.
    private func spreadIndex(for spread: Spread?, in newSpreads: [Spread]) -> Int {
        switch spread {
        case .transition(let transition)?:
            let index = transition.index(in: newSpreads) { if case .transition(let other) = $0 { other } else { nil } }
            if let index { return index }
            // The transition was removed, so the page behind it is shown.
            if isGoingBack, let lastPage = model.chapter(transition.before)?.pages.last,
               let end = newSpreads.lastIndex(where: { $0.pages.contains { $0.page == lastPage } }) { return end }
            let next = model.chapter(transition.after) ?? model.chapter(transition.before)
            return next?.pages.first.flatMap { page in newSpreads.firstIndex { $0.pages.contains { $0.page == page } } } ?? 0
        case .pages(let pages)?:
            let kept = pages.contains { $0.page == keptPage } ? newSpreads.firstIndex { $0.pages.contains { $0.page == keptPage } } : nil
            return newSpreads.firstIndex(of: .pages(pages)) ?? kept ?? newSpreads.firstIndex { spread in spread.pages.contains { other in pages.contains { $0.page == other.page } } } ?? 0
        case nil:
            let page = model.current.pages.indices.contains(model.page) ? model.current.pages[model.page] : nil
            return newSpreads.firstIndex { $0.pages.contains { $0.page == page } } ?? 0
        }
    }

    func adjacentPages(_ page: ReaderPage) -> (pages: [ReaderPage], isStacked: Bool) {
        let pages = spreads.first { $0.pages.contains { $0.page == page } }?.pages.map(\.page) ?? [page]
        // A split page would be in the list twice.
        if pages.count < 2 || pages[0] == pages[1] { return ([page], false) }
        return (model.mode == .rightToLeft ? pages.reversed() : pages, false)
    }

    // parity: reader.keep-zoom
    /// Applies the zoom of the current spread to the others.
    private func applyZoomToOthers() {
        guard options.keepsZoom, let zoom = (views[index] as? SpreadView)?.zoomToKeep else { return }
        lastZoom = zoom
        resetOtherZooms()
    }
    private func resetOtherZooms() {
        for (i, view) in views where i != index { (view as? SpreadView)?.resetZoom(options.keepsZoom ? lastZoom : nil) }
    }

    private func reloadSpreads(isFirst: Bool = false) {
        applyZoomToOthers()
        needsReload = false
        let newSpreads = model.spreads(in: bounds.size)
        guard !newSpreads.isEmpty else { return }
        let current = spreads.indices.contains(index) ? spreads[index] : nil
        touchedIndex = nil
        let oldViews = Dictionary(uniqueKeysWithValues: views.compactMap { i, view in spreads.indices.contains(i) ? (spreads[i], view) : nil })
        let hasSameOptions = renderedOptions == options.pageLayoutOptions()
        renderedOptions = options.pageLayoutOptions()
        // If the current page was hidden, the next one is shown.
        let remaining = current.map { current in
            current.pages.isEmpty || current.pages.contains { model.chapter($0.page.chapter)?.pages.contains($0.page) != false } ? current
                : (spreads[index...] + spreads[..<index].reversed()).first { $0.pages.contains { model.chapter($0.page.chapter)?.pages.contains($0.page) == true } } ?? current
        }
        let replacement = isFirst ? nil : (current?.pages.first?.page).flatMap(model.replacement)
        index = newSpreads.firstIndex { $0.pages.contains { $0.page == replacement } } ?? spreadIndex(for: isFirst ? nil : remaining, in: newSpreads)
        let hasPairs = canPairPages(options: options, mode: model.mode, frame: bounds.size.readerFrame)
        if model.hasPairs != hasPairs { Task { model.hasPairs = hasPairs } }
        spreads = newSpreads
        views = [:]
        // Spreads that stay keep their view with its zoom, so that nothing flickers.
        for (spread, view) in oldViews {
            if hasSameOptions, let i = newSpreads.firstIndex(of: spread), abs(i - index) <= 1 { views[i] = view } else { view.removeFromSuperview() }
        }
        let length = CGFloat(spreads.count) * stride
        scroll.contentSize = isVertical ? CGSize(width: bounds.width, height: length) : CGSize(width: length, height: bounds.height)
        scroll.contentOffset = offset(of: index)
        updateViews()
        spreadSettled()
    }

    /// Creates the views of the current spread and the ones next to it.
    private func updateViews() {
        let nearby = max(index - 1, 0)...min(index + 1, spreads.count - 1)
        for (i, view) in views where abs(i - index) > 2 {
            view.removeFromSuperview()
            views[i] = nil
        }
        for i in nearby where views[i] == nil {
            switch spreads[i] {
            case .transition(let transition): views[i] = TransitionView(transition, model: model)
            case .pages(let pages):
                let spread = spreads[i]
                let view = SpreadView(pages, model: model, startsAtEnd: i < index, lastZoom: options.keepsZoom ? lastZoom : nil) { [weak self] in
                    guard let self, spreads.indices.contains(index), spreads[index] == spread else { return }
                    reportVisibleEnd()
                    if model.isRunning { setAutomatic(true) }
                }
                // Otherwise a zoomed page would take the swipe down and only bounce.
                view.pan.require(toFail: pullToClose)
                views[i] = view
            }
            scroll.addSubview(views[i]!)
        }
        for (i, view) in views {
            view.transform = .identity
            view.frame = CGRect(origin: offset(of: i), size: bounds.size)
        }
        applyPageTurnEffect()
        scroll.accessibilityElements = views[index].map { [$0] }
    }

    /// Applies the page turn effect. The spreads are side by side in the scroll view, so an effect other than sliding has to keep them in place.
    // parity: reader.page-turns
    private func applyPageTurnEffect() {
        let style = options.pageTurn
        guard stride > 0, style != .slide || hasPageTurnEffect else { return }
        hasPageTurnEffect = style != .slide
        let offset = scroll.contentOffset
        let slot = (isVertical ? offset.y : offset.x) / stride
        let last = CGFloat(spreads.count - 1)
        let position = min(max(isMirrored ? last - slot : slot, 0), last)
        for (i, view) in views {
            // 0 for the current spread, 1 when it is turned away, and negative before it appears.
            let progress = position - CGFloat(i)
            let (staysInPlace, visibleLength) = (abs(progress) < 1 && progress != 0 && (style == .fade || style == .cover && progress > 0), (1 - progress) * stride - Self.gap)
            let origin = self.offset(of: i)
            view.transform = staysInPlace ? CGAffineTransform(translationX: offset.x - origin.x, y: offset.y - origin.y) : .identity
            view.alpha = style == .fade ? max(1 - abs(progress), 0) : 1
            guard staysInPlace, style == .cover else { view.layer.mask = nil; continue }
            // Pages have transparent margins, so the lower page is cut off where the upper one begins.
            let mask = view.layer.mask ?? CALayer()
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            mask.backgroundColor = UIColor.black.cgColor
            mask.frame = isVertical ? CGRect(x: 0, y: 0, width: bounds.width, height: max(visibleLength, 0))
                : CGRect(x: isMirrored ? bounds.width - max(visibleLength, 0) : 0, y: 0, width: max(visibleLength, 0), height: bounds.height)
            view.layer.mask = mask
            CATransaction.commit()
        }
    }

    func pageSizeChanged(_ page: ReaderPage) {
        // A wide page can change the pairs after it.
        if spreads != model.spreads(in: bounds.size) { reload() }
    }
    /// Reports the current page to the model once its end was visible.
    private func reportVisibleEnd() {
        guard let lastPage = spreads[index].pages.last?.page, (views[index] as? SpreadView)?.isAtEnd == true,
              !spreads.indices.contains(index + 1) || !spreads[index + 1].pages.contains(where: { $0.page == lastPage }) else { return }
        model.pageEndSeen(lastPage)
    }

    private func spreadSettled() {
        switch spreads[index] {
        case .transition(let transition): model.transitionReached(transition)
        case .pages(let pages):
            if !pages.contains(where: { $0.page == keptPage }) { keptPage = pages.first?.page }
            if let first = pages.first { model.pageReached(first.page, lastPage: pages.last?.page, offset: 0) }
        }
        let nearbyPages = [index, index + 1, index - 1].filter(spreads.indices.contains).flatMap { spreads[$0].pages.map(\.page) }
        let visiblePages = spreads[index].pages.map(\.page)
        model.loadAround(visiblePages.isEmpty ? Array(nearbyPages.prefix(1)) : visiblePages)
        reportVisibleEnd()
        if model.isRunning { setAutomatic(true) }
    }

    private func showSpread(_ target: Int, animated: Bool) {
        guard spreads.indices.contains(target) else { return }
        applyZoomToOthers()
        isGoingBack = target < index
        index = target
        updateViews()
        // Without a distance UIKit never reports the end of the animation.
        let animated = animated && scroll.contentOffset != offset(of: target)
        isTurningPage = animated
        scroll.setContentOffset(offset(of: target), animated: animated)
        if !animated { applyPageTurnEffect() }
        spreadSettled()
        if !animated { setNeedsLayout() }
    }

    func turn(_ step: Int) {
        guard laidOutSize != .zero, !spreads.isEmpty else { return }
        // A page larger than the screen scrolls to its end first.
        if (views[index] as? SpreadView)?.advance(step, isMirrored: isMirrored, animated: animatesTurns) == true { return setAutomatic(model.isRunning) }
        showSpread(index + step, animated: animatesTurns)
    }
    var size: CGSize { bounds.size }
    var isZoomed: Bool { (views[index] as? SpreadView)?.isZoomed == true }
    private var animatesTurns: Bool { options.animatesTurns && !UIAccessibility.isReduceMotionEnabled }

    func go(to page: ReaderPage, offset: Double) {
        if needsReload { reloadSpreads() }
        func shows(_ spread: Spread) -> Bool { spread.pages.contains { $0.page == page } }
        // The second half of a split page is a spread of its own.
        guard let target = offset < 0.5 ? spreads.firstIndex(where: shows) : spreads.lastIndex(where: shows) else { return }
        showSpread(target, animated: false)
    }

    func redraw(_ page: ReaderPage) {
        for (i, view) in views where spreads[i].pages.contains(where: { $0.page == page }) {
            view.removeFromSuperview()
            views[i] = nil
        }
        updateViews()
    }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        setAutomatic(window != nil && model.isRunning)
    }

    func setAutomatic(_ isOn: Bool) {
        automaticTurn?.cancel()
        automaticTurn = nil
        guard isOn, spreads.indices.contains(index) else { return }
        // This is called again after every page turn and when a page has loaded, so each page gets its full time.
        switch options.nextAutomaticStep(isLoaded: spreads[index].pages.allSatisfy(\.page.isSettled), isLast: index == spreads.count - 1, hasMore: model.openChapters.last?.isLoading == true) {
        case .turnAfter(let seconds):
            automaticTurn = Task { [weak self] in
                try? await Task.sleep(for: .seconds(seconds))
                if !Task.isCancelled { self?.model.turn(1) }
            }
        case .waitForPage: break
        // A task, as the model may be calling this right now.
        case .stop: Task { [weak model] in model?.isAutomatic = false }
        }
    }

    func scrollViewWillBeginDragging(_ scrollView: UIScrollView) {
        isTurningPage = false
        if !scroll.isDecelerating { applyZoomToOthers() }
        model.userMovedPages()
    }
    func scrollViewDidScroll(_ scrollView: UIScrollView) {
        applyPageTurnEffect()
        guard scroll.isDragging || scroll.isDecelerating, stride > 0 else { return }
        let along = isVertical ? scroll.contentOffset.y : scroll.contentOffset.x
        let slot = min(max(Int((along / stride).rounded()), 0), spreads.count - 1)
        let nearest = isMirrored ? spreads.count - 1 - slot : slot
        guard nearest != index else { return }
        isGoingBack = nearest < index
        index = nearest
        updateViews()
        spreadSettled()
    }
    private func turnEnded() {
        isTurningPage = false
        // Resets the zoom of pages that were left.
        resetOtherZooms()
        if needsReload { setNeedsLayout() }
    }
    func scrollViewDidEndDecelerating(_ scrollView: UIScrollView) { turnEnded() }
    func scrollViewDidEndDragging(_ scrollView: UIScrollView, willDecelerate: Bool) { if !willDecelerate { turnEnded() } }
    func scrollViewDidEndScrollingAnimation(_ scrollView: UIScrollView) { turnEnded() }

    private func page(at point: CGPoint) -> ReaderPage? { (views[index] as? SpreadView)?.page(at: convert(point, to: views[index])) }

    /// The spread that the finger touched. The scroll may have turned to another one since.
    private var touchedSpread: Int { touchedIndex ?? index }
    private func erase(_ area: EraseArea) {
        let touchedSpread = touchedSpread
        // Stops the page turn that the finger started.
        for pan in [scroll.panGestureRecognizer, pullToClose, (views[touchedSpread] as? SpreadView)?.pan] {
            pan?.isEnabled = false
            pan?.isEnabled = true
        }
        showSpread(touchedSpread, animated: !UIAccessibility.isReduceMotionEnabled)
        guard let (page, region, area) = (views[touchedSpread] as? SpreadView)?.mapArea(area) else { return }
        model.pageRubbed(page, region, area)
    }
    override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? {
        if !isMoving { touchedIndex = index }
        return super.hitTest(point, with: event)
    }

    // MARK: Swiping down closes

    override func gestureRecognizerShouldBegin(_ gesture: UIGestureRecognizer) -> Bool {
        guard gesture === pullToClose else { return super.gestureRecognizerShouldBegin(gesture) }
        let velocity = pullToClose.velocity(in: self)
        return options.swipeCloses && !isVertical && velocity.y > abs(velocity.x) * 2 && (views[index] as? SpreadView)?.isAtTop != false
    }
    @objc private func pullChanged() {
        let distance = max(pullToClose.translation(in: self).y, 0)
        switch pullToClose.state {
        case .changed: scroll.transform = CGAffineTransform(translationX: 0, y: distance)
        case .ended where distance > 140 || pullToClose.velocity(in: self).y > 1200: model.wantsClose = true
        case .ended, .cancelled, .failed: UIView.animate(withDuration: 0.25) { self.scroll.transform = .identity }
        default: break
        }
    }
}
