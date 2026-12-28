import Foundation

/// What the app writes for one of its widgets. They are a program of their own that knows nothing else: no library, no settings.
public struct WidgetPage: Codable, Equatable, Sendable {
    public var title: String
    public var series: [Series]
    /// In place of series, when there are none to show.
    public var empty: String
    public var light: Look
    public var dark: Look

    public init(title: String, series: [Series], empty: String, light: Look, dark: Look) {
        (self.title, self.series, self.empty, self.light, self.dark) = (title, series, empty, light, dark)
    }

    public struct Series: Codable, Equatable, Sendable {
        public var title: String
        public var line: String
        /// The name of its file in the same folder. That one may come later.
        public var cover: String?
        /// Where a tap leads.
        public var address: String

        public init(title: String, line: String, cover: String?, address: String) {
            (self.title, self.line, self.cover, self.address) = (title, line, cover, address)
        }
    }

    /// Colors of the theme. Without one, it is the system's.
    public struct Look: Codable, Equatable, Sendable {
        public var card: RGBA?
        public var text: RGBA?
        public var muted: RGBA?
        public var fill: RGBA?

        public init(card: RGBA?, text: RGBA?, muted: RGBA?, fill: RGBA?) {
            (self.card, self.text, self.muted, self.fill) = (card, text, muted, fill)
        }
    }

    public struct RGBA: Codable, Equatable, Sendable {
        public var red, green, blue, opacity: Double

        public init(red: Double, green: Double, blue: Double, opacity: Double) {
            (self.red, self.green, self.blue, self.opacity) = (red, green, blue, opacity)
        }
    }
}

/// The widgets there are. Their names stay: iOS keeps them for every widget that was placed.
public enum WidgetName: String, CaseIterable, Sendable {
    case reading, new
}
