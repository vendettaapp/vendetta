import SwiftUI
import VendettaCore

/// A tracker's colours and shapes, resolved for the current appearance.
// parity: app.themes
struct Palette: Equatable {
    private var colors: [String: Color] = [:]
    var cornerRadius: CGFloat = 10
    /// Width divided by height.
    var coverAspect: CGFloat = 2 / 3
    /// Set when the reader picked a variant instead of following the device.
    var forcedScheme: ColorScheme?
    /// Colours for genres, by name. Empty when they aren't shown.
    var genres: [String: Color] = [:]
    /// How components are drawn, whatever their colours.
    // parity: page.styles
    var style = Palette.usualStyle
    private static let usualStyle = styleNamed(ids: [])

    init() {}

    init(tracker: Tracker, scheme: ColorScheme) {
        let theme = tracker.theme
        let id = tracker.themeOverride ?? (scheme == .dark ? theme.dark : theme.light)
        guard let variant = theme.variants.first(where: { $0.id == id }) else { return }
        colors = variant.colors.compactMapValues(Color.init(hex:))
        cornerRadius = theme.cornerRadius
        style = styleNamed(ids: [AppSettings.shared.options.style, theme.style])
        coverAspect = theme.coverAspect
        if tracker.themeOverride != nil { forcedScheme = variant.dark ? .dark : .light }
        apply(AppSettings.shared.options, tracker: tracker.id, isDark: variant.dark)
    }

    /// The user's own wishes come after the tracker's.
    private mutating func apply(_ options: AppOptions, tracker: String, isDark: Bool) {
        if let hex = options.accent, let accent = Color(hex: hex) {
            (colors["primary"], colors["link"]) = (accent, accent)
            colors["onPrimary"] = accent.isBright ? .black : .white
        }
        if options.blackBackground, isDark { colors["background"] = .black }
        if let radius = options.corners.radius { cornerRadius = radius }
        if options.showsGenreColors { genres = (options.genreColors[tracker] ?? [:]).compactMapValues(Color.init(hex:)) }
    }

    func named(_ name: String) -> Color? { colors[name] }
    /// Few themes have colours for each status, so those fall back like the marks of the library do.
    func color(_ name: String?) -> Color? {
        guard let name else { return nil }
        if let own = colors[name] { return own }
        return switch name {
        case "reading": TrackingStatus.reading.color(self)
        case "completed": TrackingStatus.completed.color(self)
        case "onHold": TrackingStatus.onHold.color(self)
        case "dropped": TrackingStatus.dropped.color(self)
        case "planned": TrackingStatus.planned.color(self)
        default: nil
        }
    }

    /// For a section that asks for another style than its page.
    func with(style name: String?) -> Palette {
        guard let name, name != style.id else { return self }
        var copy = self
        copy.style = styleNamed(ids: [name, style.id])
        return copy
    }
    /// Buttons, chips and whatever else is tapped.
    var control: AnyShape { style.controls == .capsule ? AnyShape(.capsule) : AnyShape(.rect(cornerRadius: min(cornerRadius, 8), style: .continuous)) }
    /// Above the parts of a page and of the reader's own lists.
    var heading: Font {
        switch style.heading {
        case .usual: .title3.bold()
        case .large: .title2.bold()
        case .strip: .headline
        }
    }
    var panel: RoundedRectangle { RoundedRectangle(cornerRadius: style.panel == .outlined ? cornerRadius : cornerRadius * 1.5, style: .continuous) }

    /// The room inside a box. Without a box to see, what is in it stands in line with the headings.
    func inset(_ size: CGFloat, isTinted: Bool = false) -> EdgeInsets {
        style.panel == .plain && !isTinted ? EdgeInsets(top: size / 2, leading: 0, bottom: size / 2, trailing: 0) : EdgeInsets(top: size, leading: size, bottom: size, trailing: size)
    }

    var background: Color { colors["background"] ?? Color(.systemBackground) }
    var card: Color { colors["card"] ?? Color(.secondarySystemBackground) }
    /// Behind the rows of a list. Some themes have cards that can hardly be told from what is behind them.
    var group: Color {
        let (a, b) = (card.parts, background.parts)
        return zip(a, b).allSatisfy { abs($0 - $1) < 0.03 } ? fill : card
    }
    var fill: Color { colors["fill"] ?? Color(.tertiarySystemFill) }
    var border: Color { colors["border"] ?? Color(.separator) }
    var text: Color { colors["text"] ?? .primary }
    var muted: Color { colors["mutedText"] ?? .secondary }
    var primary: Color { colors["primary"] ?? .accentColor }
    var onPrimary: Color { colors["onPrimary"] ?? .white }
    var link: Color { colors["link"] ?? .accentColor }
    var star: Color { colors["star"] ?? .yellow }

    /// Behind one of several that was picked, and the text on it.
    var chosen: Color { style.isTinted ? primary.opacity(0.15) : primary }
    var onChosen: Color { style.isTinted ? link : onPrimary }

    /// Behind the top of a page, for trackers that want something there.
    var bar: Color? { colors["bar"] }
    var onBar: Color { colors["onBar"] ?? .white }

    func rank(_ position: Int) -> Color { colors["rank\(position)"] ?? .black.opacity(0.65) }
}

extension EnvironmentValues {
    private struct PaletteKey: EnvironmentKey {
        nonisolated(unsafe) static let defaultValue = MainActor.assumeIsolated { Palette() }
    }
    var palette: Palette {
        get { self[PaletteKey.self] }
        set { self[PaletteKey.self] = newValue }
    }
}

extension Corners {
    var radius: CGFloat? {
        switch self {
        case .tracker: nil
        case .square: 0
        case .small: 5
        case .large: 14
        }
    }
}
