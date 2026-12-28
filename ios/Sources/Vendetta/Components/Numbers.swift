import SwiftUI
import VendettaCore

struct NumbersView: View {
    let set: NumberSet

    var body: some View {
        switch set.layout {
        case .strip: StatStrip(stats: set.items)
        case .sites: RatingsRow(items: set.items)
        case .boxes: NumberBoxes(items: set.items)
        case .bars, .columns, .stack: BarList(items: set.items, layout: set.layout)
        }
    }
}

extension Stat {
    /// As its site writes it, or else its amount in short.
    var text: String { value.isEmpty ? Texts.short(amount ?? 0) : value }
}

private struct NumberBoxes: View {
    let items: [Stat]
    @Environment(\.palette) private var palette

    var body: some View {
        LazyVGrid(columns: [GridItem(.flexible(), spacing: 10), GridItem(.flexible(), spacing: 10)], spacing: 10) {
            ForEach(Array(items.enumerated()), id: \.offset) { _, item in
                VStack(alignment: .leading, spacing: 3) {
                    Text(item.label ?? "").font(.caption).foregroundStyle(palette.muted)
                    HStack(alignment: .firstTextBaseline, spacing: 6) {
                        Text(item.text).font(.title2.bold().monospacedDigit()).foregroundStyle(palette.text)
                        if let growth = item.growth {
                            Text(growth).font(.caption.weight(.semibold).monospacedDigit())
                                .foregroundStyle((growth.hasPrefix("+") ? palette.colorNamed("positive") : growth.hasPrefix("-") || growth.hasPrefix("−") ? palette.colorNamed("destructive") : nil) ?? palette.muted)
                        }
                        ChangeMark(change: item.change)
                    }
                    .lineLimit(1).minimumScaleFactor(0.7)
                    if let note = item.note { Text(note).font(.caption2).foregroundStyle(palette.muted).lineLimit(1) }
                }
                .padding(palette.inset(12))
                .frame(maxWidth: .infinity, alignment: .leading)
                .panel(palette)
                .accessibilityElement(children: .combine)
            }
        }
        .padding(.horizontal, Sizes.margin)
    }
}

private struct BarList: View {
    let items: [Stat]
    let layout: NumberLayout
    @State private var picked: Int?
    @Environment(\.palette) private var palette

    private var most: Double { max(items.map(amount).max() ?? 1, .leastNonzeroMagnitude) }
    private func amount(_ item: Stat) -> Double { item.amount ?? 0 }
    private func color(_ item: Stat) -> Color { palette.colorNamed(item.accent) ?? palette.primary }

    var body: some View {
        switch layout {
        case .columns where items.count <= 12: columns
        case .stack: stack
        default: rows
        }
    }

    /// The highest says how many it is, or the one that was tapped.
    private var columns: some View {
        let named = picked ?? items.firstIndex { amount($0) == most }
        return HStack(alignment: .bottom, spacing: 4) {
            ForEach(Array(items.enumerated()), id: \.offset) { index, item in
                VStack(spacing: 4) {
                    Text(index == named ? item.text : " ").font(.caption2.weight(.semibold)).foregroundStyle(palette.text).fixedSize().frame(maxWidth: 1)
                    UnevenRoundedRectangle(topLeadingRadius: 3, topTrailingRadius: 3).fill(color(item).opacity(index == named ? 1 : 0.7)).frame(height: max(96 * amount(item) / most, 2))
                    Text(item.label ?? "").font(.caption2).foregroundStyle(palette.muted).lineLimit(1).minimumScaleFactor(0.7)
                }
                .frame(maxWidth: .infinity, alignment: .bottom)
                .contentShape(.rect)
                .onTapGesture { withAnimation(.snappy) { picked = picked == index ? nil : index } }
                .accessibilityElement(children: .ignore).accessibilityLabel([item.label, item.text].compactMap(\.self).joined(separator: ": "))
            }
        }
        .monospacedDigit()
        .frame(height: 136, alignment: .bottom)
        .padding(.horizontal, Sizes.margin)
    }

    private var stack: some View {
        let shown = items.filter { amount($0) > 0 }
        let sum = max(shown.map(amount).reduce(0, +), .leastNonzeroMagnitude)
        return VStack(alignment: .leading, spacing: 12) {
            GeometryReader { space in
                let room = space.size.width - 2 * CGFloat(max(shown.count - 1, 0))
                // What the smallest take more than their part comes off the largest.
                let widths = shown.map { max(room * amount($0) / sum, 3) }
                let spare = widths.reduce(0, +) - room
                HStack(spacing: 2) {
                    ForEach(Array(shown.enumerated()), id: \.offset) { index, item in
                        color(item).frame(width: widths[index] - (widths[index] == widths.max() ? spare : 0))
                    }
                }
            }
            .frame(height: 12).clipShape(.capsule).accessibilityHidden(true)
            LazyVGrid(columns: [GridItem(.adaptive(minimum: 140), spacing: 20, alignment: .leading)], spacing: 8) {
                ForEach(Array(shown.enumerated()), id: \.offset) { _, item in
                    ActionLink(action: item.action) {
                        HStack(spacing: 6) {
                            Circle().fill(color(item)).frame(width: 8, height: 8)
                            Text(item.label ?? "").foregroundStyle(palette.text).lineLimit(1)
                            Spacer(minLength: 0)
                            Text(item.text).foregroundStyle(palette.muted)
                        }
                        .contentShape(.rect)
                    }
                    .accessibilityElement(children: .combine)
                }
            }
            .font(.footnote.monospacedDigit())
        }
        .padding(.horizontal, Sizes.margin)
    }

    private var rows: some View {
        Grid(alignment: .leading, horizontalSpacing: 12, verticalSpacing: 10) {
            ForEach(Array(items.enumerated()), id: \.offset) { _, item in
                GridRow {
                    ActionLink(action: item.action) {
                        HStack(spacing: 6) {
                            if let icon = symbol(item.icon) { Image(systemName: icon).foregroundStyle(palette.muted) }
                            Text(item.label ?? "").fontWeight(.semibold).foregroundStyle(palette.text).lineLimit(1)
                        }
                    }
                    GeometryReader { space in
                        palette.control.fill(color(item)).frame(width: max(space.size.width * amount(item) / most, 3))
                    }
                    .frame(height: 10)
                    Text(item.text).foregroundStyle(palette.muted).gridColumnAlignment(.trailing)
                }
                .accessibilityElement(children: .combine)
            }
        }
        .font(.footnote.monospacedDigit())
        .padding(.horizontal, Sizes.margin)
    }
}
