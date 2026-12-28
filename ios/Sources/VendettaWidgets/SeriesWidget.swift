import SwiftUI
import WidgetKit
import WidgetShare

struct SeriesWidget: View {
    @Environment(\.widgetFamily) private var family
    @Environment(\.colorScheme) private var scheme
    let entry: SeriesEntry

    /// Where iOS takes the background away, as beside the bed, the theme's text may not be readable.
    @Environment(\.showsWidgetContainerBackground) private var hasBackground
    private var colors: WidgetPage.Look? { !hasBackground ? nil : scheme == .dark ? entry.page?.dark : entry.page?.light }
    private var series: [WidgetPage.Series] { entry.page?.series ?? [] }

    var body: some View {
        content
            .redacted(reason: entry.isSample ? .placeholder : [])
            // Hidden on the locked phone if widgets are turned off there.
            .privacySensitive()
            // Large text still leaves room for the covers.
            .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
            .containerBackground(for: .widget) { colors?.card.map(Color.init) ?? Color(.secondarySystemBackground) }
            .widgetURL(isWide ? library : series.first.flatMap(\.url) ?? library)
    }
    private let library = URL(string: "vendetta://library")
    /// The others have room for one series, and iOS takes a tap anywhere for the whole of them.
    private var isWide: Bool { family == .systemMedium }

    @ViewBuilder private var content: some View {
        switch family {
        case .accessoryInline: inline
        case .accessoryRectangular: rectangular
        default:
            if series.isEmpty {
                message.font(.footnote).foregroundStyle(muted).multilineTextAlignment(.center).minimumScaleFactor(0.7).frame(maxWidth: .infinity, maxHeight: .infinity)
            } else if isWide { row } else { seriesView }
        }
    }

    private var text: Color { colors?.text.map(Color.init) ?? .primary }
    private var muted: Color { colors?.muted.map(Color.init) ?? .secondary }

    /// Why there are no series.
    private var message: Text {
        if let page = entry.page { return Text(page.empty) }
        return WidgetFolder.appGroup == nil ? Text("not_shared") : Text("open_app")
    }

    @ViewBuilder private var inline: some View {
        if let item = series.first { Text(verbatim: item.line.isEmpty ? item.title : "\(item.title) · \(item.line)") } else { message }
    }

    private var rectangular: some View {
        VStack(alignment: .leading, spacing: 1) {
            if let title = entry.page?.title { Text(title).font(.caption).widgetAccentable() }
            if let item = series.first {
                Text(item.title).font(.headline)
                Text(item.line).font(.caption).foregroundStyle(.secondary)
            } else { message.font(.caption).lineLimit(3) }
        }
        .lineLimit(1)
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .combine)
    }

    private var seriesView: some View {
        VStack(alignment: .leading, spacing: 4) {
            cover(series[0]).aspectRatio(2 / 3, contentMode: .fit).frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            titleLines(series[0], lines: 2)
        }
        .accessibilityElement(children: .combine)
    }

    /// Below a cover: its gap, and two lines.
    @ScaledMetric(relativeTo: .caption) private var titleHeight = 36
    private let gap: CGFloat = 10

    /// As many as fit. Fewer are as small as they would be next to more.
    private var row: some View {
        GeometryReader { room in
            let width = max(room.size.height - titleHeight, 40) * 2 / 3
            let count = min(max(Int((room.size.width + gap) / (width + gap)), 1), 8)
            HStack(alignment: .top, spacing: gap) {
                ForEach(0..<count, id: \.self) { index in
                    if index < series.count { withLink(series[index]) } else { Color.clear }
                }
            }
        }
    }
    @ViewBuilder private func withLink(_ item: WidgetPage.Series) -> some View {
        let column = VStack(alignment: .leading, spacing: 4) {
            cover(item).aspectRatio(2 / 3, contentMode: .fit).frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            titleLines(item, lines: 1)
        }
        if let url = item.url { Link(destination: url) { column }.accessibilityElement(children: .combine) } else { column }
    }

    private func titleLines(_ item: WidgetPage.Series, lines: Int) -> some View {
        VStack(alignment: .leading, spacing: 1) {
            Text(item.title).font(.caption).foregroundStyle(text).lineLimit(lines)
            Text(item.line).font(.caption2).foregroundStyle(muted).lineLimit(1)
        }
        .fixedSize(horizontal: false, vertical: true)
        .layoutPriority(1)
    }

    private func cover(_ item: WidgetPage.Series) -> some View {
        (colors?.fill.map(Color.init) ?? Color(.tertiarySystemFill))
            .overlay {
                if let name = item.cover, let place = WidgetFolder.appGroup?.cover(name), let image = UIImage(contentsOfFile: place.path) {
                    fullColor(Image(uiImage: image).resizable()).scaledToFill()
                }
            }
            .clipShape(.rect(cornerRadius: 8, style: .continuous))
            .accessibilityHidden(true)
    }
    /// Covers keep their colors on a tinted home screen, where they would only be white boxes.
    @ViewBuilder private func fullColor(_ image: Image) -> some View {
        if #available(iOS 18, *) { image.widgetAccentedRenderingMode(.fullColor) } else { image }
    }
}

private extension Color {
    init(_ color: WidgetPage.RGBA) { self.init(.sRGB, red: color.red, green: color.green, blue: color.blue, opacity: color.opacity) }
}
private extension WidgetPage.Series {
    var url: URL? { URL(string: address) }
}
