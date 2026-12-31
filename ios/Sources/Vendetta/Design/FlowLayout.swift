import SwiftUI

/// Lines of views that wrap like words.
struct FlowLayout: Layout {
    var spacing: CGFloat = 8
    /// Lines that aren't full stand in the middle.
    var isCentered = false

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let frames = place(subviews, width: proposal.width ?? .infinity)
        return CGSize(width: proposal.width ?? frames.map(\.maxX).max() ?? 0, height: frames.map(\.maxY).max() ?? 0)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        let frames = place(subviews, width: bounds.width)
        for (view, frame) in zip(subviews, frames) {
            // Asked for the size that it wanted, a view may get a little less because of rounding, and cut off its text.
            let end = isCentered ? frames.filter { $0.minY == frame.minY }.map(\.maxX).max() ?? 0 : bounds.width
            view.place(at: CGPoint(x: bounds.minX + frame.minX + (bounds.width - end) / 2, y: bounds.minY + frame.minY), proposal: frame.width < bounds.width ? .unspecified : ProposedViewSize(frame.size))
        }
    }

    private func place(_ subviews: Subviews, width: CGFloat) -> [CGRect] {
        var x: CGFloat = 0, y: CGFloat = 0, line: CGFloat = 0
        return subviews.map { view in
            var size = view.sizeThatFits(.unspecified)
            size.width = min(size.width, width)
            if x > 0, x + size.width > width {
                x = 0
                y += line + spacing
                line = 0
            }
            defer {
                x += size.width + spacing
                line = max(line, size.height)
            }
            return CGRect(origin: CGPoint(x: x, y: y), size: size)
        }
    }
}
