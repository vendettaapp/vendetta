import SwiftUI
import UIKit
import VendettaCore

/// Pages with a box that the user drags around an area. `box` and the rects of the pages are in pixels of `canvas`, which holds all pages.
struct CropBoxScreen<Buttons: View>: View {
    let pages: [(DecodedPage, CGRect)]
    let canvas: CGSize
    let hint: String
    /// The box is what is below a line.
    var onlyMovesTop = false
    @Binding var box: CGRect
    let cancel: () -> Void
    @ViewBuilder let buttons: Buttons

    var body: some View {
        ZStack {
            Color.black.ignoresSafeArea()
            CropBoxCanvas(pages: pages, canvas: canvas, onlyMovesTop: onlyMovesTop, box: $box).ignoresSafeArea()
            VStack(spacing: 0) {
                // In the same place as in the reader.
                HStack(spacing: 12) {
                    Button(action: cancel) { RoundLabel(symbol: "xmark") }.accessibilityLabel(T.common.cancel)
                    Text(hint)
                        .font(.subheadline.weight(.semibold)).multilineTextAlignment(.center).lineLimit(2).minimumScaleFactor(0.8)
                        .padding(.horizontal, Sizes.margin).frame(minHeight: 44).pillOverPage()
                        .frame(maxWidth: .infinity)
                    Color.clear.frame(width: 44, height: 44)
                }
                .padding(.vertical, 8)
                Spacer()
                // Not plain, as that would fade the background of a disabled button too.
                HStack(spacing: 12) { buttons }.buttonStyle(PressStyle()).padding(.bottom, 8)
            }
            .buttonStyle(.plain)
            .foregroundStyle(.white)
            .padding(.horizontal, Sizes.margin)
        }
        .environment(\.colorScheme, .dark)
        // Without an element around them, each button would be modal by itself, and hide the others from VoiceOver.
        .accessibilityElement(children: .contain)
        .accessibilityAddTraits(.isModal)
        .accessibilityAction(.escape, cancel)
    }
}
struct CropBoxLabel: View {
    let text: String
    @Environment(\.isEnabled) private var isEnabled
    var body: some View {
        Text(text).font(.subheadline.weight(.semibold)).opacity(isEnabled ? 1 : 0.5).lineLimit(1).minimumScaleFactor(0.7).padding(.horizontal, 12).frame(maxWidth: .infinity, minHeight: 48)
    }
}

private struct CropBoxCanvas: UIViewRepresentable {
    let pages: [(DecodedPage, CGRect)]
    let canvas: CGSize
    let onlyMovesTop: Bool
    @Binding var box: CGRect
    func makeUIView(context: Context) -> CropBoxView { CropBoxView(pages, canvas: canvas, onlyMovesTop: onlyMovesTop, box: box) { box = $0 } }
    func updateUIView(_ view: CropBoxView, context: Context) { view.show(box) }
}

/// The pages at the width of the screen. Dragging an edge of the box changes the box, dragging elsewhere scrolls.
private final class CropBoxView: UIScrollView, UIGestureRecognizerDelegate {
    private struct Edges: OptionSet {
        let rawValue: Int
        static let left = Edges(rawValue: 1), top = Edges(rawValue: 2), right = Edges(rawValue: 4), bottom = Edges(rawValue: 8)
    }
    private let canvas: CGSize
    private let onlyMovesTop: Bool
    private var box: CGRect
    private let onChange: (CGRect) -> Void
    /// Contains the pages.
    private let contentView = UIView()
    private let pageViews: [(view: SlicedImageView, rect: CGRect)]
    private let (shade, line, corners) = (CAShapeLayer(), CAShapeLayer(), CAShapeLayer())
    private let drag = UIPanGestureRecognizer()
    private var draggedEdges: Edges = []
    private var start = (box: CGRect.zero, finger: CGPoint.zero)
    private var displayLink: CADisplayLink?
    private var lastSize = CGSize.zero
    private var scale: CGFloat { contentView.bounds.width / max(canvas.width, 1) }

    init(_ pages: [(DecodedPage, CGRect)], canvas: CGSize, onlyMovesTop: Bool, box: CGRect, onChange: @escaping (CGRect) -> Void) {
        (self.canvas, self.onlyMovesTop, self.box, self.onChange) = (canvas, onlyMovesTop, box, onChange)
        pageViews = pages.map { (SlicedImageView(), $0.1) }
        super.init(frame: .zero)
        contentInsetAdjustmentBehavior = .never
        showsHorizontalScrollIndicator = false
        indicatorStyle = .white
        for (page, view) in zip(pages, pageViews) {
            view.view.show(page.0)
            contentView.addSubview(view.view)
        }
        addSubview(contentView)
        shade.fillRule = .evenOdd
        shade.fillColor = UIColor.black.withAlphaComponent(0.6).cgColor
        (line.fillColor, line.strokeColor, line.lineWidth) = (nil, UIColor.white.cgColor, 1.5)
        (corners.fillColor, corners.strokeColor, corners.lineWidth, corners.lineCap, corners.lineJoin) = (nil, UIColor.white.cgColor, 5, .round, .round)
        // With a shadow, to be visible on white pages, too.
        for layer in [line, corners] { (layer.shadowColor, layer.shadowOpacity, layer.shadowRadius, layer.shadowOffset) = (UIColor.black.cgColor, 0.6, 2, .zero) }
        for layer in [shade, line, corners] {
            layer.actions = ["path": NSNull()]
            self.layer.addSublayer(layer)
        }
        drag.addTarget(self, action: #selector(handleDrag))
        drag.delegate = self
        drag.maximumNumberOfTouches = 1
        addGestureRecognizer(drag)
        panGestureRecognizer.require(toFail: drag)
    }
    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

    func show(_ newBox: CGRect) {
        guard newBox != box, draggedEdges.isEmpty else { return }
        box = newBox
        draw()
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        guard lastSize != bounds.size, bounds.width > 0 else { return }
        lastSize = bounds.size
        let width = longStripWidth(width: bounds.width, height: bounds.height, pointSize: 1)
        let height = (width * canvas.height / max(canvas.width, 1)).rounded()
        // Leaves room for the buttons above and below.
        let bars = (top: safeAreaInsets.top + 68, bottom: safeAreaInsets.bottom + 72)
        let visibleHeight = bounds.height - bars.top - bars.bottom
        let centering = max((visibleHeight - height) / 2, 0)
        contentInset = UIEdgeInsets(top: bars.top + centering, left: 0, bottom: bars.bottom + centering, right: 0)
        contentSize = CGSize(width: bounds.width, height: height)
        contentView.frame = CGRect(x: (bounds.width - width) / 2, y: 0, width: width, height: height)
        for (view, rect) in pageViews {
            view.frame = rect.applying(CGAffineTransform(scaleX: scale, y: scale))
        }
        let middle = box.midY * scale - bars.top - visibleHeight / 2
        contentOffset = CGPoint(x: 0, y: min(max(middle, -contentInset.top), height + contentInset.bottom - bounds.height))
        draw()
    }

    /// The box in points.
    private var boxOnScreen: CGRect { CGRect(x: contentView.frame.minX + box.minX * scale, y: box.minY * scale, width: box.width * scale, height: box.height * scale) }
    private func draw() {
        let rect = boxOnScreen
        let shadePath = CGMutablePath()
        shadePath.addRect(contentView.frame)
        shadePath.addRect(rect)
        shade.path = shadePath
        line.path = CGPath(rect: rect, transform: nil)
        let inner = rect.insetBy(dx: 2.5, dy: 2.5)
        let markLength = min(22, inner.width / 3, inner.height / 3)
        let cornerPath = CGMutablePath()
        for (x, y, h, v) in [(inner.minX, inner.minY, 1.0, 1.0), (inner.maxX, inner.minY, -1, 1), (inner.minX, inner.maxY, 1, -1), (inner.maxX, inner.maxY, -1, -1)] {
            cornerPath.move(to: CGPoint(x: x + h * markLength, y: y))
            cornerPath.addLine(to: CGPoint(x: x, y: y))
            cornerPath.addLine(to: CGPoint(x: x, y: y + v * markLength))
        }
        corners.path = cornerPath
    }

    /// The edges near a finger.
    private func edgesNear(at point: CGPoint) -> Edges {
        let (rect, tolerance) = (boxOnScreen, 28.0)
        if onlyMovesTop { return abs(point.y - rect.minY) <= tolerance ? .top : [] }
        guard rect.insetBy(dx: -tolerance, dy: -tolerance).contains(point) else { return [] }
        // In a small box, the closer edge.
        func near(_ low: CGFloat, _ high: CGFloat, _ value: CGFloat, _ first: Edges, _ last: Edges) -> Edges {
            let (a, b) = (abs(value - low), abs(value - high))
            return min(a, b) > tolerance || value > low && value < high && min(a, b) > max((high - low) / 3, 8) ? [] : a < b ? first : last
        }
        return near(rect.minX, rect.maxX, point.x, .left, .right).union(near(rect.minY, rect.maxY, point.y, .top, .bottom))
    }

    override func gestureRecognizerShouldBegin(_ gesture: UIGestureRecognizer) -> Bool {
        guard gesture === drag else { return super.gestureRecognizerShouldBegin(gesture) }
        // The finger has already moved a little.
        let (point, moved) = (drag.location(in: self), drag.translation(in: self))
        let finger = CGPoint(x: point.x - moved.x, y: point.y - moved.y)
        draggedEdges = edgesNear(at: finger)
        start = (box, finger)
        return !draggedEdges.isEmpty
    }

    @objc private func handleDrag() {
        switch drag.state {
        case .began:
            displayLink = CADisplayLink(target: self, selector: #selector(scrollAtEdge))
            displayLink?.add(to: .main, forMode: .common)
            fallthrough
        case .changed: updateBox()
        default:
            displayLink?.invalidate()
            (displayLink, draggedEdges) = (nil, [])
            onChange(box)
        }
    }
    private func updateBox() {
        let (point, minSize) = (drag.location(in: self), 24 / scale)
        let (x, y) = ((point.x - start.finger.x) / scale, (point.y - start.finger.y) / scale)
        var (left, top, right, bottom) = (start.box.minX, start.box.minY, start.box.maxX, start.box.maxY)
        if draggedEdges.contains(.left) { left = min(max(left + x, 0), max(right - minSize, 0)) }
        if draggedEdges.contains(.right) { right = max(min(right + x, canvas.width), min(left + minSize, canvas.width)) }
        if draggedEdges.contains(.top) { top = min(max(top + y, 0), max(bottom - minSize, 0)) }
        if draggedEdges.contains(.bottom) { bottom = max(min(bottom + y, canvas.height), min(top + minSize, canvas.height)) }
        box = CGRect(x: left, y: top, width: right - left, height: bottom - top)
        draw()
    }
    /// Scrolls when an edge is dragged to the top or bottom, as the box can be taller than the screen.
    @objc private func scrollAtEdge(_ displayLink: CADisplayLink) {
        guard !draggedEdges.isDisjoint(with: [.top, .bottom]) else { return }
        let y = drag.location(in: self).y - bounds.minY
        let (above, below) = (contentInset.top + 30 - y, y - (bounds.height - safeAreaInsets.bottom - 102))
        let step = above > 0 ? -above : below > 0 ? below : 0
        guard step != 0 else { return }
        let minOffset = -contentInset.top
        let maxOffset = max(contentSize.height + contentInset.bottom - bounds.height, minOffset)
        let next = min(max(contentOffset.y + step * 6 * (displayLink.targetTimestamp - displayLink.timestamp), minOffset), maxOffset)
        guard next != contentOffset.y else { return }
        contentOffset.y = next
        updateBox()
    }
}
