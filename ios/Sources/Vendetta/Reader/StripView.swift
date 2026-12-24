import SwiftUI
import UIKit
import VendettaCore

struct StripPages: UIViewRepresentable {
    let model: ReaderModel
    func makeUIView(context: Context) -> StripView { StripView(model: model) }
    func updateUIView(_ view: StripView, context: Context) {}
}

/// Chapters below each other in one long strip.
/// Lays pages out itself, so that pages above the reader can find out their height without anything jumping.
// parity: reader.zoom
final class StripView: UIScrollView, UIScrollViewDelegate, ReaderPager {
    private enum Row: Hashable {
        case page(ReaderPage)
        case turn(ReaderTurn)
    }

    private let model: ReaderModel
    private let content = UIView()
    private var rows: [Row] = []
    /// Where each row starts, and at last where everything ends.
    private var tops: [CGFloat] = [0]
    private var views: [Row: UIView] = [:]
    private var drawn: ReaderOptions
    private var options: ReaderOptions { model.options }
    private var laidOut = CGSize.zero
    private var needsReload = true
    private var needsPlacing = false
    /// Moving things around isn't reading.
    private var isPlacing = false
    private var isGoingUp = false
    private var lastTop: CGFloat = 0
    /// Where to be, for as long as pages on the way there may still change their height.
    private var goal: (page: ReaderPage, offset: Double)?
    /// Where a tap is scrolling to.
    private var target: CGFloat?
    private var clock: CADisplayLink?
    private var remainder: CGFloat = 0
    private var taps: ReaderTaps?
    private static let turnHeight: CGFloat = 420

    init(model: ReaderModel) {
        (self.model, drawn) = (model, model.options.forPages())
        super.init(frame: .zero)
        delegate = self
        maximumZoomScale = 3
        contentInsetAdjustmentBehavior = .never
        indicatorStyle = .white
        showsHorizontalScrollIndicator = false
        addSubview(content)
        taps = ReaderTaps(self, model: model, isMoving: { [unowned self] in isDecelerating }, page: { [unowned self] in page(at: $0) }) { [unowned self] in
            toggleZoom($0)
        }
        model.pager = self
        if model.current.pages.indices.contains(model.page) { goal = (model.current.pages[model.page], model.offset) }
    }
    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

    /// Strips get unreadably large across a wide screen.
    private var column: CGFloat { (min(bounds.width, max(500, bounds.height * 0.8)) * (1 - 2 * margin)).rounded() }
    private var gap: CGFloat { model.mode == .stripWithGaps ? options.stripGap : 0 }
    private var margin: CGFloat {
        let isSideways = bounds.width > bounds.height
        return switch options.paddingUse {
        case .always: options.padding
        case .upright: isSideways ? 0 : options.padding
        case .sideways: isSideways ? options.padding : 0
        }
    }
    /// `guess` is for pages that haven't been measured.
    private func height(_ row: Row, guess: CGFloat) -> CGFloat {
        switch row {
        case .page(let page): ((page.shape ?? guess) * column).rounded() + gap
        case .turn: Self.turnHeight
        }
    }

    // MARK: Layout

    override func layoutSubviews() {
        super.layoutSubviews()
        guard bounds.width > 0 else { return }
        if laidOut != bounds.size || needsReload {
            let isTurned = laidOut != bounds.size
            // When the screen turns, the middle stays the middle.
            if isTurned, laidOut != .zero, goal == nil, case .page(let page)? = middle(of: laidOut.height)?.row {
                goal = (page, middle(of: laidOut.height)?.offset ?? 0)
            }
            if isTurned { setZoomScale(1, animated: false) }
            laidOut = bounds.size
            rebuild()
        } else if needsPlacing {
            place()
        }
        update()
    }

    func measured(_ page: ReaderPage) {
        needsPlacing = true
        setNeedsLayout()
    }

    func reload() {
        needsReload = true
        setNeedsLayout()
    }

    private func rebuild() {
        needsReload = false
        // New pages may have to load ahead.
        looked = []
        if drawn != options.forPages() {
            drawn = options.forPages()
            views.values.forEach { $0.removeFromSuperview() }
            views = [:]
        }
        var new = model.leadingTurn.map { [Row.turn($0)] } ?? []
        for chapter in model.opened where chapter.isReady {
            new += chapter.pages.map { .page($0) }
            if let turn = model.turn(after: chapter) { new.append(.turn(turn)) }
        }
        place(new)
    }

    /// Works out where every row goes, while what is being looked at stays where it is.
    private func place(_ new: [Row]? = nil) {
        isPlacing = true
        needsPlacing = false
        defer { isPlacing = false }
        let start = bounds.minY
        let top = start / zoomScale
        let (oldRows, oldTops) = (rows, tops)
        let index = max((tops.firstIndex { $0 > top } ?? tops.count) - 1, 0)
        let anchor = rows.indices.contains(index) ? (row: rows[index], above: top - tops[index], below: tops[index + 1] - top) : nil

        if let new { rows = new }
        tops = [0]
        // Pages of one chapter tend to be alike.
        var guess: CGFloat = 1.45
        for row in rows {
            if case .page(let page) = row, let shape = page.shape { guess = shape }
            tops.append(tops[tops.count - 1] + height(row, guess: guess))
        }
        let size = CGSize(width: bounds.width, height: max(tops[rows.count], 1))
        let scaled = CGSize(width: size.width * zoomScale, height: size.height * zoomScale)
        content.bounds = CGRect(origin: .zero, size: size)
        content.center = CGPoint(x: size.width * zoomScale / 2, y: size.height * zoomScale / 2)
        if contentSize != scaled { contentSize = scaled }
        for (row, view) in views {
            if let index = rows.firstIndex(of: row) { view.frame = frame(index) } else {
                view.removeFromSuperview()
                views[row] = nil
            }
        }

        if let goal, let index = rows.firstIndex(of: .page(goal.page)) {
            show(index, goal.offset)
        } else if let anchor {
            var y = top
            if let index = self.index(of: anchor.row) {
                // Reading down, a page that arrives grows out of view. Going up, it grows away from what was just read.
                let isWhole = abs(tops[index + 1] - tops[index] - anchor.above - anchor.below) < 1
                y = isWhole || !isGoingUp ? tops[index] + anchor.above : tops[index + 1] - anchor.below
            } else if let next = oldRows.indices.dropFirst(index + 1).first(where: { self.index(of: oldRows[$0]) != nil }) {
                // A break that had nothing to say is gone, so what came after it stays put.
                y = tops[self.index(of: oldRows[next])!] - (oldTops[next] - top)
            }
            let limit = max(contentSize.height - bounds.height, 0)
            // Unlike contentOffset, this doesn't stop a scroll that is going on. Even so, only when something above really changed.
            if abs(y - top) * zoomScale > 0.5 { bounds.origin.y = min(max(y * zoomScale, 0), limit) }
            // A tap that is still scrolling has to end up in the same place on the page.
            if let target, abs(bounds.minY - start) > 1 {
                let moved = min(max(target + bounds.minY - start, 0), limit)
                self.target = moved
                setContentOffset(CGPoint(x: contentOffset.x, y: moved), animated: true)
            }
        }
        lastTop = bounds.minY
    }

    private func index(of row: Row) -> Int? {
        if let index = rows.firstIndex(of: row) { return index }
        guard case .turn(let turn) = row else { return nil }
        return rows.firstIndex { if case .turn(let other) = $0 { turn.became(other) } else { false } }
    }

    private func frame(_ index: Int) -> CGRect {
        let height = tops[index + 1] - tops[index]
        if case .turn = rows[index] { return CGRect(x: 0, y: tops[index], width: bounds.width, height: height) }
        return CGRect(x: (bounds.width - column) / 2, y: tops[index], width: column, height: height - gap)
    }

    /// `offset` 0 puts the top of the row at the top of the screen, anything else that part of it in the middle.
    private func show(_ index: Int, _ offset: Double) {
        let y = offset > 0 ? (tops[index] + (tops[index + 1] - tops[index]) * offset) * zoomScale - bounds.height / 2 : tops[index] * zoomScale
        contentOffset = CGPoint(x: contentOffset.x, y: min(max(y, 0), max(contentSize.height - bounds.height, 0)))
    }

    private func update() {
        guard !rows.isEmpty else { return }
        let (top, bottom) = (bounds.minY / zoomScale, bounds.maxY / zoomScale)
        let margin = laidOut.height
        let first = max((tops.firstIndex { $0 > top - margin } ?? 1) - 1, 0)
        let last = min((tops.firstIndex { $0 >= bottom + margin } ?? rows.count) - 1, rows.count - 1)
        guard first <= last else { return }
        let near = Set(rows[first...last])
        for (row, view) in views where !near.contains(row) {
            view.removeFromSuperview()
            views[row] = nil
        }
        for index in first...last where views[rows[index]] == nil {
            let row = rows[index]
            let view: UIView
            switch row {
            case .turn(let turn): view = TurnView(turn, model: model)
            case .page(let page):
                let page = PageView(page, model: model)
                page.onLoad = { [weak self] in self?.setNeedsLayout() }
                view = page
            }
            view.frame = frame(index)
            content.addSubview(view)
            views[row] = view
        }

        var visible: [ReaderPage] = []
        for index in first...last where tops[index + 1] > top + 1 && tops[index] < bottom - 1 {
            switch rows[index] {
            case .turn(let turn): model.see(turn)
            case .page(let page):
                visible.append(page)
                // Only once its picture was there to see, all the way down.
                if page.isLoaded, bottom >= tops[index + 1] - gap - 8 { model.seen(page) }
            }
        }
        if visible != looked, !visible.isEmpty {
            looked = visible
            model.look(at: visible)
        }
    }
    private var looked: [ReaderPage] = []

    // MARK: Moving

    private func middle(of height: CGFloat) -> (row: Row, offset: Double)? {
        guard !rows.isEmpty else { return nil }
        let y = (bounds.minY + height / 2) / zoomScale
        let index = min(max((tops.firstIndex { $0 > y } ?? tops.count) - 1, 0), rows.count - 1)
        return (rows[index], min(max((y - tops[index]) / max(tops[index + 1] - tops[index], 1), 0), 1))
    }

    func scrollViewDidScroll(_ scrollView: UIScrollView) {
        guard !isPlacing, !isZooming, laidOut != .zero, !needsReload else { return }
        if bounds.minY != lastTop { isGoingUp = bounds.minY < lastTop }
        lastTop = bounds.minY
        // The first layout and the slider say themselves where they are.
        if goal != nil, !isTracking, !isDecelerating, target == nil, clock == nil { return }
        goal = nil
        switch middle(of: bounds.height) {
        case (.page(let page), let offset)?: model.reached(page, offset: offset)
        case (.turn(let turn), _)?: model.reached(turn)
        case nil: break
        }
    }
    func scrollViewWillBeginDragging(_ scrollView: UIScrollView) {
        target = nil
        goal = nil
        model.moved()
    }
    func scrollViewWillBeginZooming(_ scrollView: UIScrollView, with view: UIView?) { goal = nil }
    override func accessibilityScroll(_ direction: UIAccessibilityScrollDirection) -> Bool {
        goal = nil
        return super.accessibilityScroll(direction)
    }
    func scrollViewDidEndScrollingAnimation(_ scrollView: UIScrollView) { target = nil }
    func scrollViewShouldScrollToTop(_ scrollView: UIScrollView) -> Bool {
        goal = nil
        return true
    }
    func viewForZooming(in scrollView: UIScrollView) -> UIView? { content }

    func go(to page: ReaderPage, offset: Double) {
        guard laidOut != .zero else { return goal = (page, offset) }
        if needsReload { rebuild() }
        guard let index = rows.firstIndex(of: .page(page)) else { return }
        // Ends a scroll that is still running down.
        setContentOffset(contentOffset, animated: false)
        target = nil
        goal = (page, offset)
        isPlacing = true
        show(index, offset)
        isPlacing = false
        lastTop = bounds.minY
        model.reached(page, offset: offset)
        update()
    }

    func turn(_ step: Int) {
        goal = nil
        let limit = max(contentSize.height - bounds.height, 0)
        let next = min(max((target ?? contentOffset.y) + CGFloat(step) * bounds.height * options.tapScroll, 0), limit)
        guard abs(next - contentOffset.y) > 1 else { return }
        let isAnimated = options.animatesTurns && !UIAccessibility.isReduceMotionEnabled
        target = isAnimated ? next : nil
        setContentOffset(CGPoint(x: contentOffset.x, y: next), animated: isAnimated)
    }

    func redraw(_ page: ReaderPage) {
        views.removeValue(forKey: .page(page))?.removeFromSuperview()
        place()
        update()
    }

    func automate(_ isOn: Bool) {
        clock?.invalidate()
        clock = nil
        guard isOn else { return }
        goal = nil
        clock = CADisplayLink(target: self, selector: #selector(tick))
        clock?.add(to: .main, forMode: .common)
    }
    @objc private func tick(_ clock: CADisplayLink) {
        guard !isTracking, !isDecelerating, target == nil else { return }
        let limit = contentSize.height - bounds.height
        if contentOffset.y >= limit - 1 {
            // More may still be loading.
            if model.opened.last?.isReady == true { model.isAutomatic = false }
            return
        }
        // Offsets are whole pixels, so what is left over counts for the next time.
        remainder += options.scrollSpeed * (clock.targetTimestamp - clock.timestamp)
        let scale = traitCollection.displayScale
        let step = (remainder * scale).rounded(.down) / scale
        remainder -= step
        if step > 0 { contentOffset.y = min(contentOffset.y + step, limit) }
    }
    override func didMoveToWindow() {
        super.didMoveToWindow()
        automate(window != nil && model.isRunning)
    }

    private func page(at point: CGPoint) -> ReaderPage? {
        let y = point.y / zoomScale
        guard let index = tops.firstIndex(where: { $0 > y }), index > 0, case .page(let page) = rows[index - 1] else { return nil }
        return page
    }

    private func toggleZoom(_ gesture: UITapGestureRecognizer) {
        if zoomScale > 1.01 { return setZoomScale(1, animated: true) }
        let (point, size) = (gesture.location(in: content), CGSize(width: bounds.width / 2, height: bounds.height / 2))
        zoom(to: CGRect(x: point.x - size.width / 2, y: point.y - size.height / 2, width: size.width, height: size.height), animated: true)
    }
}
