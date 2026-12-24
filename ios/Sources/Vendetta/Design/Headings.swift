import SwiftUI
import VendettaCore

/// The heading of a part of the library and other lists of the reader's own, like those of pages.
struct ListHeading: View {
    let title: String
    var count: Int?
    @Environment(\.palette) private var palette

    var body: some View {
        let isStrip = palette.style.heading == .strip
        HStack(spacing: 6) {
            Text(title).foregroundStyle(palette.text)
            if let count { Text("\(count)").foregroundStyle(palette.muted).monospacedDigit() }
        }
        .font(palette.heading)
        .padding(.horizontal, Sizes.margin).padding(.vertical, isStrip ? 6 : 0)
        .frame(maxWidth: .infinity, minHeight: isStrip ? 34 : nil, alignment: .leading)
        .background(isStrip ? palette.card : .clear)
        .accessibilityElement(children: .combine).accessibilityAddTraits(.isHeader)
    }
}

/// Above what is from one day.
struct DayHeading: View {
    let day: String
    @Environment(\.palette) private var palette

    var body: some View {
        Text(day).font(.footnote.weight(.semibold)).foregroundStyle(palette.muted)
            .frame(maxWidth: .infinity, alignment: .leading).padding(.horizontal, Sizes.margin)
            .accessibilityAddTraits(.isHeader)
    }
}
