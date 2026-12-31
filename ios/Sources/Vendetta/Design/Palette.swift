import SwiftUI
import VendettaCore

/// A tracker's colors and shapes, resolved for the current appearance. Without a tracker, they are the system's.
// parity: app.themes
struct Palette: Equatable {
    private var colors: [String: Color] = [:]
    var cornerRadius: CGFloat = 10
    /// Width divided by height.
    var coverAspect: CGFloat = 2 / 3
    /// Set when the user picked a variant instead of following the device.
    var forcedScheme: ColorScheme?
    /// In light and in dark mode.
    private var borders: [Color?] = [nil, nil]
    /// Colors for genres, by name. Empty when they aren't shown.
    var genres: [String: Color] = [:]
    /// How components are drawn, whatever their colors.
    // parity: page.styles
    var style = Palette.defaultStyle
    private static let defaultStyle = resolveStyle(ids: [])

    init() {}

    init(tracker: Tracker, scheme: ColorScheme) {
        let look = resolveAppearance(tracker: tracker, options: AppSettings.shared.options, isDark: scheme == .dark, dynamicColors: nil)
        colors = look.colors.compactMapValues(Color.init(hex:))
        let other = resolveAppearance(tracker: tracker, options: AppSettings.shared.options, isDark: scheme != .dark, dynamicColors: nil).colors["border"].flatMap(Color.init(hex:))
        borders = scheme == .dark ? [other, colors["border"]] : [colors["border"], other]
        cornerRadius = look.cornerRadius
        coverAspect = look.coverAspect
        if look.isUserSelected { forcedScheme = look.isDark ? .dark : .light }
        genres = look.genres.compactMapValues(Color.init(hex:))
        style = look.style
    }

    func colorNamed(_ name: String?) -> Color? { name.flatMap { colors[$0] } }

    /// For a section that asks for another style than its page.
    func withStyle(style name: String?) -> Palette {
        guard let name, name != style.id, let other = Self.styles[name] else { return self }
        var copy = self
        copy.style = other
        return copy
    }
    private static let styles = Dictionary(uniqueKeysWithValues: VendettaCore.styles().map { ($0.id, $0) })
    /// Buttons, chips and whatever else is tapped.
    var control: AnyShape { style.controls == .capsule ? AnyShape(.capsule) : AnyShape(.rect(cornerRadius: min(cornerRadius, 8), style: .continuous)) }
    /// Above the parts of a page and of the user's own lists.
    var heading: Font {
        switch style.heading {
        case .default: .title3.bold()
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
    /// Behind the rows of a list.
    var group: Color { colors["group"] ?? card }
    var fill: Color { colors["fill"] ?? Color(.tertiarySystemFill) }
    var border: Color { colors["border"] ?? Color(.separator) }
    /// The same for the lines between the rows of a list. UIKit draws them, and keeps the color of rows that are there when the device turns dark.
    /// This one changes by itself.
    var separator: Color {
        let (light, dark) = (UIColor(borders[0] ?? border), UIColor(borders[1] ?? border))
        return Color(UIColor { $0.userInterfaceStyle == .dark ? dark : light })
    }
    var text: Color { colors["text"] ?? .primary }
    var muted: Color { colors["mutedText"] ?? .secondary }
    var primary: Color { colors["primary"] ?? .accentColor }
    /// The accent where it is drawn on the background, such as for checkmarks and bars. `primary` is for what stands behind text.
    // parity: app.contrast
    var mark: Color { colors["mark"] ?? primary }
    var onMark: Color { colors["onMark"] ?? onPrimary }
    var onPrimary: Color { colors["onPrimary"] ?? .white }
    var link: Color { colors["link"] ?? .accentColor }
    var star: Color { colors["star"] ?? .yellow }

    /// Behind one of several that was picked, and the text on it. A test in the core's published.rs measures both.
    var selected: Color { style.isTinted ? primary.opacity(0.1) : primary }
    var onSelected: Color { style.isTinted ? link : onPrimary }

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
