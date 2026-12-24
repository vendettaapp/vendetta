import SwiftUI
import UIKit
import VendettaCore

/// A page, or two next to each other, that can be zoomed.
final class LeafView: UIView, UIScrollViewDelegate {
    private let model: ReaderModel
    private let scroll = UIScrollView()
    private let content = UIView()
    /// From left to right.
    private let pages: [PageView]
    private let startsAtEnd: Bool
    private var laidOut = CGSize.zero
    /// Something changed about how much of it was seen.
    private let changed: () -> Void
    var pan: UIPanGestureRecognizer { scroll.panGestureRecognizer }

    init(_ pieces: [Leaf.Piece], model: ReaderModel, startsAtEnd: Bool, changed: @escaping () -> Void) {
        self.model = model
        self.startsAtEnd = startsAtEnd
        self.changed = changed
        let inOrder = pieces.map { PageView($0.page, $0.part, model: model) }
        pages = model.mode == .rightToLeft ? inOrder.reversed() : inOrder
        super.init(frame: .zero)
        scroll.delegate = self
        scroll.maximumZoomScale = 4
        scroll.showsVerticalScrollIndicator = false
        scroll.showsHorizontalScrollIndicator = false
        scroll.contentInsetAdjustmentBehavior = .never
        scroll.scrollsToTop = false
        pages.forEach(content.addSubview)
        scroll.addSubview(content)
        addSubview(scroll)
        for page in pages {
            page.onLoad = { [weak self] in
                self?.fit()
                self?.changed()
            }
        }
    }
    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

    override func layoutSubviews() {
        super.layoutSubviews()
        guard laidOut != bounds.size else { return }
        scroll.frame = bounds
        fit()
        // One that was loaded already may be seen whole now.
        Task { [weak self] in self?.changed() }
    }

    private func fit() {
        let room = bounds.size
        guard room.width > 0 else { return }
        laidOut = room
        scroll.zoomScale = 1
        let options = model.options
        // Width divided by height, of all pages at the same height.
        let ratio = pages.reduce(0) { $0 + 1 / max($1.shape, 0.01) }
        let whole = min(room.height, room.width / ratio)
        var height = switch options.fit {
        case .screen: whole
        case .width: room.width / ratio
        case .height: room.height
        case .original: pages.compactMap { $0.page.size?.height }.max().map { $0 / max(traitCollection.displayScale, 1) } ?? whole
        }
        // A piece of a strip would be too narrow to read whole, so it scrolls instead.
        if options.fit == .screen, ratio < 1 / 3 { height = room.width / ratio }
        if options.fit == .screen, options.wide == .zoom, pages.count == 1, ratio > 1.1, room.height > room.width { height = room.height }
        var x: CGFloat = 0
        for page in pages {
            let width = (height / max(page.shape, 0.01)).rounded()
            page.frame = CGRect(x: x, y: 0, width: width, height: height)
            x += width
        }
        content.bounds = CGRect(x: 0, y: 0, width: x, height: height)
        content.center = CGPoint(x: x / 2, y: height / 2)
        scroll.contentSize = content.bounds.size
        centre()
        // Going back, a page starts where reading it ended.
        let right = max(x - room.width, 0)
        let isMirrored = model.mode == .rightToLeft
        let side: CGFloat = switch options.start {
        case .automatic: isMirrored != startsAtEnd ? right : 0
        case .left: 0
        case .center: right / 2
        case .right: right
        }
        scroll.contentOffset = CGPoint(x: side - scroll.contentInset.left,
                                       y: startsAtEnd && options.start == .automatic ? max(height - room.height, 0) - scroll.contentInset.top : -scroll.contentInset.top)
    }
    private func centre() {
        let (room, size) = (scroll.bounds.size, scroll.contentSize)
        let (x, y) = (max((room.width - size.width) / 2, 0), max((room.height - size.height) / 2, 0))
        scroll.contentInset = UIEdgeInsets(top: y, left: x, bottom: y, right: x)
    }
    func viewForZooming(in scrollView: UIScrollView) -> UIView? { content }
    func scrollViewDidScroll(_ scrollView: UIScrollView) { if isAtBottom { changed() } }
    func scrollViewDidZoom(_ scrollView: UIScrollView) { centre() }

    var isAtBottom: Bool { laidOut != .zero && scroll.contentOffset.y + scroll.bounds.height >= scroll.contentSize.height - 8 }
    var isAtTop: Bool { scroll.zoomScale < 1.01 && scroll.contentOffset.y <= -scroll.contentInset.top + 1 }
    func resetZoom() { if scroll.zoomScale > 1 { scroll.setZoomScale(1, animated: false) } }

    /// Moves on inside the page. False when there is nothing more of it in that direction.
    func advance(_ step: Int, isMirrored: Bool) -> Bool {
        let (room, size, now) = (scroll.bounds.size, scroll.contentSize, scroll.contentOffset)
        let sideways = CGFloat(isMirrored ? -step : step)
        let (right, bottom) = (max(size.width - room.width, 0), max(size.height - room.height, 0))
        let x = min(max(now.x + sideways * room.width * 0.8, 0), right)
        let y = min(max(now.y + CGFloat(step) * room.height * 0.8, 0), bottom)
        // Across first, then the next row.
        if right > 8, abs(x - now.x) > 8 {
            scroll.setContentOffset(CGPoint(x: x, y: now.y), animated: true)
        } else if bottom > 8, abs(y - now.y) > 8 {
            let start = right > 8 ? (sideways > 0 ? 0 : right) : now.x
            scroll.setContentOffset(CGPoint(x: start, y: y), animated: true)
        } else {
            return false
        }
        return true
    }

    func page(at point: CGPoint) -> ReaderPage? {
        (pages.first { $0.bounds.contains($0.convert(point, from: self)) } ?? pages.first)?.page
    }

    func toggleZoom(_ gesture: UITapGestureRecognizer) {
        if scroll.zoomScale > 1.01 { return scroll.setZoomScale(1, animated: true) }
        let (point, size) = (gesture.location(in: content), CGSize(width: scroll.bounds.width / 2.5, height: scroll.bounds.height / 2.5))
        scroll.zoom(to: CGRect(x: point.x - size.width / 2, y: point.y - size.height / 2, width: size.width, height: size.height), animated: true)
    }
}
