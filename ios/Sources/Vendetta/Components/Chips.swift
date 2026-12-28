import SwiftUI
import VendettaCore

struct ChipsView: View {
    let set: ChipSet

    var body: some View {
        if set.layout == .row {
            Sideways { HStack(spacing: Sizes.chipGap) { ForEach(Array(set.groups.flatMap(\.chips).enumerated()), id: \.offset) { _, chip in ChipView(chip: chip) } } }
        } else {
            VStack(alignment: .leading, spacing: 18) {
                ForEach(Array(set.groups.enumerated()), id: \.offset) { _, group in GroupView(group: group, layout: set.layout, limit: set.limit.map(Int.init)) }
            }
            .padding(.horizontal, Sizes.margin)
        }
    }

    private struct GroupView: View {
        let group: ChipGroup
        let layout: ChipLayout
        let limit: Int?
        @State private var isOpen = false
        @State private var showsSpoilers = false
        @Environment(\.palette) private var palette

        var body: some View {
            // One more is not worth a button.
            let open = isOpen || limit.map { group.chips.count <= $0 + 1 } ?? true ? group.chips : Array(group.chips.prefix(limit ?? 0))
            let rest = group.chips.count - open.count
            let shown = showsSpoilers ? open + group.spoilers : open
            VStack(alignment: .leading, spacing: 8) {
                if let title = group.title { Text(title).font(.footnote.weight(.semibold)).foregroundStyle(palette.muted).accessibilityAddTraits(.isHeader) }
                switch layout {
                case .wrap, .row:
                    FlowLayout(spacing: 8) {
                        ForEach(Array(shown.enumerated()), id: \.offset) { _, chip in ChipView(chip: chip) }
                        if rest > 0 { more(rest) }
                    }
                case .columns:
                    LazyVGrid(columns: [GridItem(.flexible(), spacing: 8), GridItem(.flexible(), spacing: 8)], spacing: 8) {
                        ForEach(Array(shown.enumerated()), id: \.offset) { _, chip in ChipView(chip: chip, isWide: true) }
                    }
                    if rest > 0 { more(rest) }
                }
                // parity: series.spoiler-tags
                if !group.spoilers.isEmpty, !showsSpoilers {
                    Button(T.counts.spoilerTags(group.spoilers.count)) { withAnimation(.snappy) { showsSpoilers = true } }
                        .buttonStyle(.plain).font(.footnote.weight(.semibold)).foregroundStyle(palette.link).frame(minHeight: Sizes.chip)
                }
            }
        }

        private func more(_ count: Int) -> some View {
            Button { withAnimation(.snappy) { isOpen = true } } label: {
                Text("+\(count)").font(.footnote.weight(.semibold)).foregroundStyle(palette.link).padding(.horizontal, 12).frame(minHeight: Sizes.chip).contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityLabel(T.counts.more(count))
        }
    }
}

struct ChipView: View {
    let chip: Chip
    /// Only its picture, where many stand side by side. Holding it shows the name.
    var isShort = false
    /// Fills a column.
    var isWide = false
    /// Next to a cover, where several have to fit.
    var isSmall = false
    /// Whether its picture could not be loaded, so that only the name says what it is.
    @State private var isUnknown = false
    @Environment(AppModel.self) private var app
    @Environment(\.seriesInfo) private var info
    @Environment(\.palette) private var palette
    @Environment(\.perform) private var perform

    var body: some View {
        if let action = chip.action {
            Button { perform(action) } label: { label }.buttonStyle(PressStyle())
                .contextMenu {
                    if isShort { SwiftUI.Section(chip.text) { Button(T.series.`open`, systemImage: "arrow.up.right") { perform(action) } } }
                    if let tracker = app.tracker, info?.genres.contains(chip.text) == true {
                        GenreColorPicker(tracker: tracker.id, genre: chip.text).pickerStyle(.menu)
                        HideGenreButton(tracker: tracker.id, genre: chip.text)
                    }
                }
        } else {
            label
        }
    }

    @ViewBuilder private var label: some View {
        let content = HStack(spacing: 5) {
            if chip.image != nil { SiteIcon(image: chip.image, flag: chip.flag, isUnknown: $isUnknown) } else if let flag = chip.flag.flatMap({ flagEmoji(country: $0) }) { Text(flag) }
            if let icon = symbol(chip.icon) { Image(systemName: icon).font(.caption2) }
            if let detail = chip.detail { Text(detail).fontWeight(.regular).foregroundStyle(palette.muted) }
            if let color = palette.genres[chip.text] { GenreSquare(color: color) }
            if !isShort || isUnknown { Text(chip.text).lineLimit(1) }
            if !isShort, let count = chip.count { Text(count).fontWeight(.regular).foregroundStyle(palette.muted).monospacedDigit() }
            if let weight = chip.weight, weight > 1 { Image(systemName: weight > 2 ? "chevron.up.2" : "chevron.up").font(.system(size: 9, weight: .bold)).foregroundStyle(palette.link) }
            if isWide { Spacer(minLength: 0) }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(chip.text)
        let color = chip.accent.flatMap(palette.colorNamed)
        if isSmall {
            // Facts are quiet boxes; what can be opened has a line around it.
            content.font(.caption.weight(.semibold)).lineLimit(1).foregroundStyle(color ?? palette.text)
                .padding(.horizontal, 9).frame(minHeight: 28)
                .background(color?.opacity(0.2) ?? (chip.action == nil ? palette.fill.opacity(0.7) : .clear), in: palette.control)
                .overlay { if chip.action != nil { palette.control.stroke(palette.border, lineWidth: 1) } }
                .contentShape(palette.control)
        } else {
            content.foregroundStyle(color ?? palette.text).chip(palette: palette)
        }
    }
}

/// A site's own icon, with the flag of the language it is in.
// parity: series.link-icons
struct SiteIcon: View {
    let image: String?
    let flag: String?
    @Binding var isUnknown: Bool
    @State private var picture: UIImage?
    @ScaledMetric(relativeTo: .footnote) private var size = 20.0
    @Environment(\.displayScale) private var scale
    @Environment(\.palette) private var palette

    var body: some View {
        Group {
            if let picture { Image(uiImage: picture).resizable().scaledToFit() } else { Image(systemName: "globe").foregroundStyle(palette.muted) }
        }
        .frame(width: size, height: size)
        .clipShape(.rect(cornerRadius: size * 0.24, style: .continuous))
        .overlay(alignment: .bottomTrailing) {
            if let emoji = flag.flatMap({ flagEmoji(country: $0) }) {
                // Flags are wide; a circle shows their middle, or the left of those whose stars are there.
                Text(emoji).font(.system(size: size * 0.8)).fixedSize()
                    .frame(width: size * 0.55, height: size * 0.55, alignment: ["CN", "US", "TW", "MY"].contains(flag?.uppercased()) ? .leading : .center).clipShape(.circle)
                    .overlay { Circle().strokeBorder(palette.card, lineWidth: 0.5) }
                    .offset(x: size * 0.22, y: size * 0.18)
            }
        }
        .padding(.trailing, flag == nil ? 0 : size * 0.16)
        .accessibilityHidden(true)
        .task(id: image) {
            guard let url = image.flatMap(URL.init(string:)) else { return isUnknown = true }
            picture = try? await ImageLoader.shared.image(url, pixels: Int(size * scale))
            if !Task.isCancelled { isUnknown = picture == nil }
        }
    }
}
