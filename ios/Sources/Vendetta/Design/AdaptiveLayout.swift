import SwiftUI

/// Next to each other, or below each other where text is so large that a few words fill a line.
// parity: app.large-text
struct LabelValueLayout<Content: View>: View {
    var alignment: VerticalAlignment = .center
    var spacing: CGFloat = 6
    /// Between those that stand below each other.
    var below = Sizes.lines
    @ViewBuilder let content: Content
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        let layout = typeSize.isAccessibilitySize ? AnyLayout(VStackLayout(alignment: .leading, spacing: below)) : AnyLayout(HStackLayout(alignment: alignment, spacing: spacing))
        layout { content }
    }
}

/// As wide as its content, up to this. In a row that scrolls sideways, a text would take any width.
struct WidthLimit: Layout {
    let limit: CGFloat
    init(_ limit: CGFloat) { self.limit = limit }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let limited = ProposedViewSize(width: min(proposal.width ?? limit, limit), height: proposal.height)
        return subviews.first?.sizeThatFits(limited) ?? .zero
    }
    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        // One more point, because a size that was rounded down would cut off a text that fits.
        subviews.first?.place(at: bounds.origin, proposal: ProposedViewSize(width: min(bounds.width + 1, limit), height: bounds.height))
    }
}

/// Values next to each other in columns of the same width, with lines between them. Where their words don't fit, fewer share a row.
struct StatCells<Content: View>: View {
    let count: Int
    /// How many a row has at most.
    var most = 4
    /// How high the lines are.
    var line: CGFloat = 28
    @ViewBuilder let content: Content
    @Environment(\.palette) private var palette

    var body: some View {
        StatCellsLayout(most: most, line: line) {
            content
            ForEach(0..<count, id: \.self) { _ in Rectangle().fill(palette.border).accessibilityHidden(true) }
        }
    }
}

/// The first half are the cells, the second one the lines before them.
private struct StatCellsLayout: Layout {
    let most: Int
    let line: CGFloat
    private let gap: CGFloat = 12

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let cells = subviews.prefix(subviews.count / 2)
        let width = proposal.width ?? cells.reduce(0) { $0 + $1.sizeThatFits(.unspecified).width }
        let heights = rows(cells, width).map { height($0, width) }
        return CGSize(width: width, height: heights.reduce(0, +) + gap * CGFloat(max(heights.count - 1, 0)))
    }
    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        let cells = subviews.prefix(subviews.count / 2)
        var y = bounds.minY, index = 0
        for row in rows(cells, bounds.width) {
            let height = height(row, bounds.width), widths = widths(row, bounds.width)
            var x = bounds.minX
            for (column, (cell, width)) in zip(row, widths).enumerated() {
                cell.place(at: CGPoint(x: x + width / 2, y: y + height / 2), anchor: .center, proposal: ProposedViewSize(width: width, height: height))
                // The first one of a row has none.
                subviews[cells.count + index].place(at: CGPoint(x: x, y: y + height / 2), anchor: .center, proposal: ProposedViewSize(width: column == 0 ? 0 : 1, height: column == 0 ? 0 : line))
                index += 1
                x += width
            }
            y += height + gap
        }
    }
    private func height(_ row: Subviews.SubSequence, _ width: CGFloat) -> CGFloat {
        zip(row, widths(row, width)).map { $0.sizeThatFits(ProposedViewSize(width: $1, height: nil)).height }.max() ?? 0
    }
    /// All the same, unless one needs more and the others can spare it.
    private func widths(_ row: Subviews.SubSequence, _ width: CGFloat) -> [CGFloat] {
        let even = width / CGFloat(row.count), wanted = row.map { $0.sizeThatFits(.unspecified).width }
        let spare = width - wanted.reduce(0, +)
        return spare < 0 || wanted.allSatisfy { $0 <= even } ? wanted.map { _ in even } : wanted.map { $0 + spare / CGFloat(row.count) }
    }
    /// Words may shrink a little before a row is broken.
    private func rows(_ cells: Subviews.SubSequence, _ width: CGFloat) -> [Subviews.SubSequence] {
        guard !cells.isEmpty else { return [] }
        let widest = cells.map { $0.sizeThatFits(.unspecified).width }.max() ?? 0
        let usual = min(cells.count, most)
        let columns = [usual, 2].first { $0 <= usual && widest * 0.8 <= width / CGFloat($0) } ?? 1
        return stride(from: 0, to: cells.count, by: columns).map { cells[(cells.startIndex + $0)..<min(cells.startIndex + $0 + columns, cells.endIndex)] }
    }
}

extension View {
    /// At most this many lines, and twice as many where text is so large that a few words fill one.
    func lines(_ count: Int) -> some View { modifier(Lines(count: count)) }
    /// Can be touched from a little above and below where it is lower than 44 points.
    func expandHitArea(_ height: CGFloat) -> some View { contentShape(.interaction, ExpandedHitArea(by: max(0, (44 - height) / 2))) }
    /// Text that is read stays as narrow as a page on an iPad.
    // parity: app.wide
    func readable() -> some View { frame(maxWidth: Sizes.readable, alignment: .leading) }
    /// The same for messages and buttons in the middle of a screen.
    func readableInCenter() -> some View { frame(maxWidth: Sizes.readable).frame(maxWidth: .infinity) }
    /// The same for lists, which still scroll from everywhere.
    func readableList() -> some View { modifier(ReadableList()) }
}

private struct Lines: ViewModifier {
    let count: Int
    @Environment(\.dynamicTypeSize) private var typeSize
    func body(content: Content) -> some View { content.lineLimit(typeSize.isAccessibilitySize ? count * 2 : count) }
}

private nonisolated struct ExpandedHitArea: Shape {
    let by: CGFloat
    func path(in rect: CGRect) -> Path { Path(rect.insetBy(dx: 0, dy: -by)) }
}

private struct ReadableList: ViewModifier {
    @State private var width: CGFloat = 0
    func body(content: Content) -> some View {
        content
            .contentMargins(.horizontal, width > Sizes.readable + Sizes.margin * 2 ? (width - Sizes.readable) / 2 : nil, for: .scrollContent)
            .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width = $0 }
    }
}

/// Rows below each other, two side by side where there is room for both, such as on an iPad.
struct RowList<Item, ID: Hashable, ArrowDirection: View, Row: View>: View {
    let items: [Item]
    let id: KeyPath<Item, ID>
    /// Whether something stands above this one. A line starts with it then.
    let hasHeading: (Int) -> Bool
    @ViewBuilder let heading: (Int) -> ArrowDirection
    /// Gets the number of the item and that of the line it is in.
    @ViewBuilder let row: (Int, Int, Item) -> Row
    @State private var width: CGFloat = 0
    @Environment(\.dynamicTypeSize) private var typeSize

    private struct Line {
        let number, index: Int
        let item: Item
        var isPair = false
    }

    var body: some View {
        let isWide = width >= Sizes.rowMinimum * 2 && !typeSize.isAccessibilitySize
        LazyVStack(spacing: 0) {
            ForEach(isWide ? pairs : items.enumerated().map { Line(number: $0, index: $0, item: $1) }, id: (\Line.item).appending(path: id)) { line in
                if hasHeading(line.index) { heading(line.index) }
                if isWide {
                    HStack(alignment: .top, spacing: 0) {
                        VStack(spacing: 0) { row(line.index, line.number, line.item) }.frame(maxWidth: .infinity)
                        if line.isPair {
                            VStack(spacing: 0) { row(line.index + 1, line.number, items[line.index + 1]) }.frame(maxWidth: .infinity)
                        } else {
                            Color.clear.frame(maxWidth: .infinity, maxHeight: 0)
                        }
                    }
                } else {
                    row(line.index, line.number, line.item)
                }
            }
        }
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width = $0 }
    }
    private var pairs: [Line] {
        items.indices.reduce(into: []) { all, index in
            if let last = all.last, last.index == index - 1, !last.isPair, !hasHeading(index) {
                all[all.count - 1].isPair = true
            } else {
                all.append(Line(number: all.count, index: index, item: items[index]))
            }
        }
    }
}

extension RowList where ArrowDirection == EmptyView {
    init(_ items: [Item], id: KeyPath<Item, ID>, @ViewBuilder row: @escaping (Int, Int, Item) -> Row) {
        self.init(items: items, id: id, hasHeading: { _ in false }, heading: { _ in EmptyView() }, row: row)
    }
}

/// Whether something is open over a part of a page. That part has to stay where it is until then: in another place it would be a new one,
/// and what is open would close, with all that was typed.
private nonisolated struct HasOpenSheet: PreferenceKey {
    static let defaultValue = false
    static func reduce(value: inout Bool, nextValue: () -> Bool) { value = value || nextValue() }
}
extension View {
    /// For parts of a page with sheets of their own.
    func reportsOpenSheet(while isOpen: Bool) -> some View { transformPreference(HasOpenSheet.self) { $0 = $0 || isOpen } }
    func onOpenSheetChange(_ act: @escaping (Bool) -> Void) -> some View {
        onPreferenceChange(HasOpenSheet.self) { isOpen in MainActor.assumeIsolated { act(isOpen) } }
    }
}
