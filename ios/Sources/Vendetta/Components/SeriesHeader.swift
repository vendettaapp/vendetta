import SwiftUI
import VendettaCore

// parity: series.header
struct SeriesHeader: View {
    let title: String
    let subtitle: String?
    let cover: String?
    let badges: [Badge]
    let details: [String]
    let facts, people: [Chip]
    let flag: String?
    let titles: [ChipGroup]
    /// A wide picture.
    let art: String?
    @State private var showsFullTitle = false
    @State private var showsTitles = false
    @Environment(\.showCovers) private var showCovers
    @Environment(\.previewCover) private var previewCover
    @Environment(\.palette) private var palette
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        Group {
            switch palette.style.header {
            case .beside: sideBySide
            case .facts: withFacts
            case .centered: centered
            case .art: withArt
            // Large text finds no room next to the cover.
            case .overlap: if typeSize.isAccessibilitySize { sideBySide } else { overlapping }
            }
        }
        .reportsOpenSheet(while: showsTitles)
        .sheet(isPresented: $showsTitles) { AlternativeTitlesSheet(titles: titles).environment(\.palette, palette) }
    }

    private var sideBySide: some View {
        // Side by side leaves too little room for very large text.
        let layout = typeSize.isAccessibilitySize
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: 16)) : AnyLayout(HStackLayout(alignment: .bottom, spacing: 16))
        return layout {
            headerCover(128)
            Group { if typeSize.isAccessibilitySize || showsFullTitle { titleBlock().fixedSize(horizontal: false, vertical: true) } else { fitting(128 / palette.coverAspect) } }
                .frame(maxWidth: .infinity, alignment: .leading)
        }
        .padding(.horizontal, Sizes.margin)
    }

    private func titleBlock(_ size: Font = .title2, lines most: Int? = 4, showsOther: Bool = true) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            marks
            if showsOther {
                name(size, lines: most)
                otherName
            } else {
                HStack(spacing: 6) {
                    name(size, lines: most).minimumScaleFactor(0.75)
                    if names > 1 { Image(systemName: "chevron.down").font(.caption2.bold()).foregroundStyle(palette.muted).accessibilityHidden(true) }
                }
            }
            lines.layoutPriority(1)
        }
    }
    /// Never taller than the cover: without the other name when the title needs its place, and then with a smaller title.
    private func fitting(_ height: CGFloat) -> some View {
        ViewThatFits(in: .vertical) {
            titleBlock(lines: nil)
            titleBlock(lines: nil, showsOther: false)
            titleBlock(.title3, lines: nil, showsOther: false)
            titleBlock(.headline, lines: nil, showsOther: false)
        }
        .frame(maxHeight: height, alignment: .bottomLeading)
        .fixedSize(horizontal: false, vertical: true)
    }

    private var withFacts: some View {
        VStack(alignment: .leading, spacing: 14) {
            VStack(alignment: .leading, spacing: 4) {
                name(.title2)
                otherName
            }
            HStack(alignment: .top, spacing: 14) {
                headerCover(typeSize.isAccessibilitySize ? 96 : 140)
                VStack(alignment: .leading, spacing: 12) {
                    if facts.isEmpty {
                        marks
                        lines
                    } else {
                        FlowLayout(spacing: 6) { ForEach(Array(facts.enumerated()), id: \.offset) { _, fact in ChipView(chip: fact, isSmall: true) } }
                        FlowLayout(spacing: 6) { ForEach(Array(people.enumerated()), id: \.offset) { _, person in ChipView(chip: withEditIcon(person), isSmall: true) } }
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
        }
        .padding(.horizontal, Sizes.margin)
    }

    /// Among so many facts, it shows that this is a person.
    private func withEditIcon(_ person: Chip) -> Chip {
        var person = person
        person.icon = person.icon ?? "pencil"
        return person
    }

    private var centered: some View {
        VStack(spacing: 12) {
            headerCover(156)
            VStack(spacing: 6) {
                name(.title2)
                otherName
                marks
                Text(details.joined(separator: " · ")).font(.footnote).foregroundStyle(palette.muted).lineLimit(2)
            }
            .multilineTextAlignment(.center)
        }
        .frame(maxWidth: .infinity)
        .padding(.horizontal, Sizes.margin)
    }

    private var withArt: some View {
        Button { showCovers?() } label: {
            RemoteImage(art ?? cover, size: 560, placeholder: previewCover).frame(height: 460)
                .overlay { LinearGradient(stops: [.init(color: .clear, location: 0.25), .init(color: palette.background.opacity(0.8), location: 0.65), .init(color: palette.background, location: 1)], startPoint: .top, endPoint: .bottom) }
                .stretches()
                // Up behind the bar.
                .padding(.top, -120)
                .ignoresSafeArea(edges: .horizontal)
        }
        .buttonStyle(PressStyle())
        .allowsHitTesting(showCovers != nil)
        .accessibilityLabel(T.series.covers)
        .overlay(alignment: .bottomLeading) {
            VStack(alignment: .leading, spacing: 6) {
                // The picture can have any color there.
                marks.background(palette.background.opacity(0.75), in: palette.control)
                name(.largeTitle)
                otherName
                Text(details.joined(separator: " · ")).font(.footnote).foregroundStyle(palette.muted).lineLimit(2)
            }
            .padding(.horizontal, Sizes.margin)
        }
        .padding(.top, -12)
    }

    /// The picture goes up behind the bar. What stands on it is white in every theme. Series without one have their cover there, blurred.
    private var overlapping: some View {
        let above: CGFloat = 108
        return HStack(alignment: .top, spacing: 14) {
            Button { showCovers?() } label: {
                Cover(url: cover, width: 112, placeholder: previewCover).padding(2).background(palette.background, in: .rect(cornerRadius: palette.cornerRadius + 2, style: .continuous))
            }
            .buttonStyle(PressStyle()).allowsHitTesting(showCovers != nil).accessibilityLabel(T.series.covers).accessibilityHidden(showCovers == nil)
            VStack(alignment: .leading, spacing: 8) {
                // It grows upwards when the title is long.
                VStack(alignment: .leading, spacing: 4) {
                    // The creators stand below, by themselves.
                    let details = details.filter { line in !people.contains { line.contains($0.text) } }
                    if !details.isEmpty { Text(details.joined(separator: " · ")).font(.footnote.weight(.medium)).foregroundStyle(.white.opacity(0.85)).lineLimit(1) }
                    name(.title2, lines: 3, color: .white).minimumScaleFactor(0.7)
                    otherName(.white.opacity(0.85), lines: 1)
                }
                .shadow(color: .black.opacity(0.5), radius: 6)
                .padding(.bottom, 10)
                .frame(height: above, alignment: .bottom)
                marks
                if !people.isEmpty { FlowLayout(spacing: 6) { ForEach(Array(people.enumerated()), id: \.offset) { _, person in ChipView(chip: person, isSmall: true) } } }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .padding(.horizontal, Sizes.margin)
        .padding(.top, 208 - above)
        .background(alignment: .top) {
            RemoteImage(cover, size: 60, placeholder: previewCover).frame(height: 340).blur(radius: 30, opaque: true)
                .overlay { if let art { RemoteImage(art, size: 560, isClear: true) } }
                .overlay { LinearGradient(colors: [.black.opacity(0.25), .black.opacity(0.65)], startPoint: .top, endPoint: .bottom) }
                .stretches()
                .offset(y: -132).padding(.bottom, -132)
                .ignoresSafeArea(edges: .horizontal)
                .allowsHitTesting(false).accessibilityHidden(true)
        }
    }

    private func headerCover(_ width: CGFloat) -> some View {
        Button { showCovers?() } label: { Cover(url: cover, width: width, placeholder: previewCover).shadow(color: .black.opacity(0.3), radius: 12, y: 6) }
            .buttonStyle(PressStyle())
            .allowsHitTesting(showCovers != nil)
            .accessibilityLabel(T.series.covers)
            .accessibilityHidden(showCovers == nil)
    }
    @ViewBuilder private var marks: some View {
        if !badges.isEmpty { HStack(spacing: 6) { ForEach(badges, id: \.text) { BadgeView(badge: $0) } } }
    }
    private func name(_ size: Font, lines: Int? = 4, color: Color? = nil) -> some View {
        // Some are whole sentences, and would push everything else off the screen.
        Text(title).font(size.bold()).foregroundStyle(color ?? palette.text).lineLimit(showsFullTitle ? nil : lines)
            .onTapGesture { if names > 1 { showsTitles = true } else { withAnimation(.snappy) { showsFullTitle.toggle() } } }
            .contextMenu { Button(T.series.copyTitle, systemImage: "doc.on.doc") { UIPasteboard.general.string = title } }
            .accessibilityAddTraits(.isHeader)
            .accessibilityHint(names > 1 ? T.series.allNames(names) : "")
    }
    private var names: Int { titles.reduce(0) { $0 + $1.chips.count } }
    /// Opens all the others, as the title does, where the tracker knows them.
    // parity: series.titles
    private var otherName: some View { otherName(palette.muted, lines: palette.style.header == .facts ? 1 : 2) }
    @ViewBuilder private func otherName(_ color: Color, lines: Int) -> some View {
        if let subtitle {
            HStack(spacing: 6) {
                if palette.style.header == .facts, let flag = flag.flatMap({ flagEmoji(country: $0) }) { Text(flag) }
                Text(subtitle).lineLimit(lines)
                if names > 1 { Image(systemName: "chevron.down").font(.caption2.bold()) }
            }
            .font(.subheadline).foregroundStyle(color)
            .contentShape(.rect)
            .onTapGesture { if names > 1 { showsTitles = true } }
            .accessibilityElement(children: .combine)
            .accessibilityAddTraits(names > 1 ? .isButton : [])
            .accessibilityHint(names > 1 ? T.series.allNames(names) : "")
        }
    }
    private var lines: some View {
        ForEach(details, id: \.self) { Text($0).font(.footnote).foregroundStyle(palette.muted).lineLimit(2) }
    }
}

extension SeriesHeader {
    init(_ set: HeaderSet) {
        self.init(title: set.title, subtitle: set.subtitle, cover: set.cover, badges: set.badges, details: set.details, facts: set.facts, people: set.people, flag: set.flag, titles: set.titles, art: set.art)
    }
}

private struct AlternativeTitlesSheet: View {
    let titles: [ChipGroup]
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            ThemedList(Array(titles.enumerated()), id: \.offset) { _, group in
                SwiftUI.Section(group.title ?? "") {
                    ForEach(Array(group.chips.enumerated()), id: \.offset) { _, chip in
                        Text(chip.text).contextMenu { Button(T.common.copy, systemImage: "doc.on.doc") { UIPasteboard.general.string = chip.text } }
                    }
                }
            }
            .navigationTitle(T.series.names)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button(T.common.done) { dismiss() } } }
        }
        .opaqueSheet()
    }
}

extension EnvironmentValues {
    private struct ShowCoversKey: EnvironmentKey {
        nonisolated(unsafe) static let defaultValue: (() -> Void)? = nil
    }
    /// Opens the viewer for all covers of the series on screen.
    var showCovers: (() -> Void)? {
        get { self[ShowCoversKey.self] }
        set { self[ShowCoversKey.self] = newValue }
    }
}
