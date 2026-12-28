import SwiftUI
import VendettaCore

/// The heading of a part of the library and other lists of the user's own, like those of pages.
struct ListHeading: View {
    let title: String
    var count: Int?
    /// Whether what stands below it is hidden, where a tap does that.
    var isCollapsed = false
    var toggleCollapsed: (() -> Void)?
    @Environment(\.palette) private var palette

    var body: some View {
        if let toggleCollapsed {
            Button(action: toggleCollapsed) { heading }.buttonStyle(.plain).accessibilityHint(isCollapsed ? T.library.unfold : T.library.fold).accessibilityAddTraits(.isHeader)
        } else {
            heading.accessibilityElement(children: .combine).accessibilityAddTraits(.isHeader)
        }
    }
    private var heading: some View {
        let isStrip = palette.style.heading == .strip
        return HStack(spacing: 6) {
            Text(title).foregroundStyle(palette.text)
            if let count { Text("\(count)").foregroundStyle(palette.muted).monospacedDigit() }
            if toggleCollapsed != nil {
                Spacer(minLength: 0)
                Image(systemName: "chevron.down").font(.footnote.weight(.semibold)).foregroundStyle(palette.muted).rotationEffect(.degrees(isCollapsed ? -90 : 0))
            }
        }
        .font(palette.heading)
        .padding(.horizontal, Sizes.margin).padding(.vertical, isStrip ? 6 : 0)
        .frame(maxWidth: .infinity, minHeight: isStrip ? 34 : nil, alignment: .leading)
        .background(isStrip ? palette.card : .clear)
        .contentShape(.rect)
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
