import SwiftUI
import UIKit
import VendettaCore

struct PagedPages: UIViewRepresentable {
    let model: ReaderModel
    func makeUIView(context: Context) -> PagedView { PagedView(model: model) }
    func updateUIView(_ view: PagedView, context: Context) {}
}

/// One leaf at a time, side by side or one below the other.
// parity: reader.spreads
final class PagedView: UIView, ReaderPager, UIScrollViewDelegate, UIGestureRecognizerDelegate {
    private let model: ReaderModel
    private let mode: ReaderMode
    private let scroll = UIScrollView()
    private var leaves: [Leaf] = []
    private var index = 0
    private var views: [Int: UIView] = [:]
    private var drawn: ReaderOptions
    private var options: ReaderOptions { model.options }
    private var needsReload = false
    private var isTurning = false
    private var isGoingBack = false
    private var laidOut = CGSize.zero
    private var taps: ReaderTaps?
    private let closing = UIPanGestureRecognizer()
    private var automatic: Task<Void, Never>?
    private static let gap: CGFloat = 16

    init(model: ReaderModel) {
        (self.model, mode, drawn) = (model, model.mode, model.options.forPages())
        super.init(frame: .zero)
        clipsToBounds = true
        scroll.isPagingEnabled = true
        scroll.delegate = self
        scroll.showsHorizontalScrollIndicator = false
        scroll.showsVerticalScrollIndicator = false
        scroll.contentInsetAdjustmentBehavior = .never
        scroll.scrollsToTop = false
        addSubview(scroll)
        taps = ReaderTaps(self, model: model, isMoving: { false }, page: { [unowned self] in page(at: $0) }) { [unowned self] in
            (views[index] as? LeafView)?.toggleZoom($0)
        }
        closing.addTarget(self, action: #selector(pull))
        closing.delegate = self
        addGestureRecognizer(closing)
        scroll.panGestureRecognizer.require(toFail: closing)
        model.pager = self
    }
    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

    private var isVertical: Bool { mode == .vertical }
    private var isMirrored: Bool { mode == .rightToLeft }
    private var stride: CGFloat { (isVertical ? bounds.height : bounds.width) + Self.gap }
    private var isMoving: Bool { scroll.isDragging || scroll.isDecelerating || isTurning }
    private func offset(of index: Int) -> CGPoint {
        let along = CGFloat(isMirrored ? leaves.count - 1 - index : index) * stride
        return isVertical ? CGPoint(x: 0, y: along) : CGPoint(x: along, y: 0)
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        guard bounds.width > 0 else { return }
        if laidOut != bounds.size {
            let isFirst = laidOut == .zero
            laidOut = bounds.size
            var frame = bounds
            if isVertical { frame.size.height += Self.gap } else { frame.size.width += Self.gap }
            scroll.frame = frame
            isTurning = false
            rebuild(isFirst: isFirst)
        } else if needsReload, !isMoving {
            rebuild()
        }
    }

    func reload() {
        needsReload = true
        setNeedsLayout()
    }

    /// Which leaf shows what is being looked at, now that the leaves are different.
    private func locate(_ leaf: Leaf?, in new: [Leaf]) -> Int {
        switch leaf {
        case .turn(let turn)?:
            let same = new.firstIndex { if case .turn(let other) = $0 { turn.became(other) } else { false } }
            if let same { return same }
            // It was left out, so reading goes on where it led.
            if isGoingBack, let last = model.chapter(turn.before)?.pages.last,
               let end = new.lastIndex(where: { $0.pieces.contains { $0.page == last } }) { return end }
            let next = model.chapter(turn.after) ?? model.chapter(turn.before)
            return next?.pages.first.flatMap { page in new.firstIndex { $0.pieces.contains { $0.page == page } } } ?? 0
        case .pages(let pieces)?:
            return new.firstIndex(of: .pages(pieces)) ?? new.firstIndex { leaf in leaf.pieces.contains { piece in pieces.contains { $0.page == piece.page } } } ?? 0
        case nil:
            let page = model.current.pages.indices.contains(model.page) ? model.current.pages[model.page] : nil
            return new.firstIndex { $0.pieces.contains { $0.page == page } } ?? 0
        }
    }

    private func rebuild(isFirst: Bool = false) {
        needsReload = false
        let new = model.leaves(isLandscape: bounds.width > bounds.height)
        guard !new.isEmpty else { return }
        let now = leaves.indices.contains(index) ? leaves[index] : nil
        let old = Dictionary(uniqueKeysWithValues: views.compactMap { i, view in leaves.indices.contains(i) ? (leaves[i], view) : nil })
        let isSame = drawn == options.forPages()
        drawn = options.forPages()
        // A page that was hidden is gone, and what came after it takes its place.
        let left = now.map { now in
            now.pieces.isEmpty || now.pieces.contains { model.chapter($0.page.chapter)?.pages.contains($0.page) != false } ? now
                : (leaves[index...] + leaves[..<index].reversed()).first { $0.pieces.contains { model.chapter($0.page.chapter)?.pages.contains($0.page) == true } } ?? now
        }
        index = locate(isFirst ? nil : left, in: new)
        let hasPairs = new.contains { $0.pieces.count > 1 } || !model.alone.isEmpty
        if model.hasPairs != hasPairs { Task { model.hasPairs = hasPairs } }
        leaves = new
        views = [:]
        // Pages that are still there keep their zoom and don't flicker.
        for (leaf, view) in old {
            if isSame, let i = new.firstIndex(of: leaf), abs(i - index) <= 1 { views[i] = view } else { view.removeFromSuperview() }
        }
        let length = CGFloat(leaves.count) * stride
        scroll.contentSize = isVertical ? CGSize(width: bounds.width, height: length) : CGSize(width: length, height: bounds.height)
        scroll.contentOffset = offset(of: index)
        fill()
        arrive()
    }

    /// Has the current leaf and its neighbours ready.
    private func fill() {
        let near = max(index - 1, 0)...min(index + 1, leaves.count - 1)
        for (i, view) in views where abs(i - index) > 2 {
            view.removeFromSuperview()
            views[i] = nil
        }
        for i in near where views[i] == nil {
            switch leaves[i] {
            case .turn(let turn): views[i] = TurnView(turn, model: model)
            case .pages(let pieces):
                let leaf = leaves[i]
                let view = LeafView(pieces, model: model, startsAtEnd: i < index) { [weak self] in
                    if let self, leaves.indices.contains(index), leaves[index] == leaf { seen() }
                }
                // Otherwise a page that scrolls inside would only bounce.
                view.pan.require(toFail: closing)
                views[i] = view
            }
            scroll.addSubview(views[i]!)
        }
        for (i, view) in views { view.frame = CGRect(origin: offset(of: i), size: bounds.size) }
        scroll.accessibilityElements = views[index].map { [$0] }
    }

    func measured(_ page: ReaderPage) {
        // A wide page can change how the others are laid out.
        if leaves != model.leaves(isLandscape: bounds.width > bounds.height) { reload() }
    }
    /// Only what was there to see, down to its end.
    private func seen() {
        guard let last = leaves[index].pieces.last, (views[index] as? LeafView)?.isAtBottom == true,
              !leaves.indices.contains(index + 1) || !leaves[index + 1].pieces.contains(where: { $0.page == last.page }) else { return }
        model.seen(last.page)
    }

    private func arrive() {
        switch leaves[index] {
        case .turn(let turn): model.reached(turn)
        case .pages(let pieces): if let first = pieces.first { model.reached(first.page, offset: 0) }
        }
        let around = [index, index + 1, index - 1].filter(leaves.indices.contains).flatMap { leaves[$0].pieces.map(\.page) }
        let shown = leaves[index].pieces.map(\.page)
        model.look(at: shown.isEmpty ? Array(around.prefix(1)) : shown)
        seen()
    }

    private func move(to target: Int, animated: Bool) {
        guard leaves.indices.contains(target) else { return }
        isGoingBack = target < index
        index = target
        fill()
        // Without a way to go, nothing would say when it is over.
        let animated = animated && scroll.contentOffset != offset(of: target)
        isTurning = animated
        scroll.setContentOffset(offset(of: target), animated: animated)
        arrive()
        if !animated { setNeedsLayout() }
    }

    func turn(_ step: Int) {
        guard laidOut != .zero, !leaves.isEmpty else { return }
        // A page that doesn't fit is read to its end first.
        if (views[index] as? LeafView)?.advance(step, isMirrored: isMirrored) == true { return }
        move(to: index + step, animated: options.animatesTurns && !UIAccessibility.isReduceMotionEnabled)
    }

    func go(to page: ReaderPage, offset: Double) {
        if needsReload { rebuild() }
        guard let target = leaves.firstIndex(where: { $0.pieces.contains { $0.page == page } }) else { return }
        move(to: target, animated: false)
    }

    func redraw(_ page: ReaderPage) {
        for (i, view) in views where leaves[i].pieces.contains(where: { $0.page == page }) {
            view.removeFromSuperview()
            views[i] = nil
        }
        fill()
    }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        automate(window != nil && model.isRunning)
    }

    func automate(_ isOn: Bool) {
        automatic?.cancel()
        automatic = isOn ? Task { [weak self] in
            while true {
                try? await Task.sleep(for: .seconds(self?.model.options.pageSeconds ?? 8))
                guard let self, !Task.isCancelled else { return }
                // A page that is still loading gets its time once it is there.
                if index == leaves.count - 1 { return model.isAutomatic = false }
                if leaves[index].pieces.allSatisfy(\.page.isLoaded) { model.turn(1) }
            }
        } : nil
    }

    func scrollViewWillBeginDragging(_ scrollView: UIScrollView) {
        isTurning = false
        model.moved()
    }
    func scrollViewDidScroll(_ scrollView: UIScrollView) {
        guard scroll.isDragging || scroll.isDecelerating, stride > 0 else { return }
        let along = isVertical ? scroll.contentOffset.y : scroll.contentOffset.x
        let slot = min(max(Int((along / stride).rounded()), 0), leaves.count - 1)
        let nearest = isMirrored ? leaves.count - 1 - slot : slot
        guard nearest != index else { return }
        isGoingBack = nearest < index
        index = nearest
        fill()
        arrive()
    }
    private func rest() {
        isTurning = false
        // Zoom doesn't stay behind on pages that were left.
        for (i, view) in views where i != index { (view as? LeafView)?.resetZoom() }
        if needsReload { setNeedsLayout() }
    }
    func scrollViewDidEndDecelerating(_ scrollView: UIScrollView) { rest() }
    func scrollViewDidEndDragging(_ scrollView: UIScrollView, willDecelerate: Bool) { if !willDecelerate { rest() } }
    func scrollViewDidEndScrollingAnimation(_ scrollView: UIScrollView) { rest() }

    private func page(at point: CGPoint) -> ReaderPage? { (views[index] as? LeafView)?.page(at: convert(point, to: views[index])) }

    // MARK: Swiping down closes

    override func gestureRecognizerShouldBegin(_ gesture: UIGestureRecognizer) -> Bool {
        guard gesture === closing else { return super.gestureRecognizerShouldBegin(gesture) }
        let speed = closing.velocity(in: self)
        return options.swipeCloses && !isVertical && speed.y > abs(speed.x) * 2 && (views[index] as? LeafView)?.isAtTop != false
    }
    @objc private func pull() {
        let distance = max(closing.translation(in: self).y, 0)
        switch closing.state {
        case .changed: scroll.transform = CGAffineTransform(translationX: 0, y: distance)
        case .ended where distance > 140 || closing.velocity(in: self).y > 1200: model.wantsClose = true
        case .ended, .cancelled, .failed: UIView.animate(withDuration: 0.25) { self.scroll.transform = .identity }
        default: break
        }
    }
}
