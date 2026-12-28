import CryptoKit
import SwiftUI
import VendettaCore
import WidgetKit
import WidgetShare

/// Fills the widgets on the home and lock screen, which are a program of their own in ios/Sources/VendettaWidgets. What they show is the core's part.
// parity: app.widgets
enum Widgets {
    /// The last call counts: the ones before must not put back what it took away.
    private static var updateNumber = 0
    /// Something was written that iOS wasn't told about yet. It is kept, because the app can end in between, and the next time finds nothing new.
    private static var needsUpdate: Bool {
        get { UserDefaults.standard.bool(forKey: "widgets.due") }
        set { UserDefaults.standard.set(newValue, forKey: "widgets.due") }
    }
    private static func requestUpdate() {
        guard needsUpdate else { return }
        WidgetCenter.shared.reloadAllTimelines()
        needsUpdate = false
    }

    /// For whenever something may have changed.
    static func update(_ app: AppModel) async {
        // What is on the home screen is the user's own.
        guard !Demo.isOn else { return }
        // A signing tool may leave out the widgets, or what they share with it.
        guard let folder = WidgetFolder.appGroup, let tracker = app.tracker else { return }
        updateNumber += 1
        let own = updateNumber
        // Often the app has just left the screen.
        let awake = BackgroundTime()
        defer { awake.end() }
        do {
            let (reading, new) = try await app.core.runInBackground { try ($0.widget(tracker: tracker.id, kind: .reading), $0.widget(tracker: tracker.id, kind: .newChapters)) }
            guard own == updateNumber else { return }
            let (light, dark) = (widgetColors(tracker, isDark: false), widgetColors(tracker, isDark: true))
            var covers: [String: String] = [:]
            for (name, content) in [(WidgetName.reading, reading), (.new, new)] {
                let series = content.series.map { series in
                    let cover = series.cover.map(coverFileName)
                    if let cover { covers[cover] = series.cover }
                    return WidgetPage.Series(title: series.title, line: series.subtitle, cover: cover, address: series.link)
                }
                let page = WidgetPage(title: content.title, series: series, empty: content.emptyText, light: light, dark: dark)
                guard folder.page(name) != page else { continue }
                needsUpdate = true
                do { try folder.write(page, for: name) } catch {
                    // Better nothing than what may be locked by now.
                    folder.remove(name)
                    Logbook.add(.warning, .app, "A widget couldn't be updated: \(error.logText)")
                }
            }
            folder.remove(except: Set(covers.keys))
            // Covers may still have to load, and a lock counts at once.
            requestUpdate()

            for (name, address) in covers where !folder.has(name) {
                guard let url = URL(string: address), let data = try? await ImageLoader.shared.image(url, pixels: 400).jpegData(compressionQuality: 0.8) else { continue }
                guard own == updateNumber else { return }
                needsUpdate = true
                try data.write(to: folder.cover(name), options: .atomic)
            }
            requestUpdate()
        } catch { Logbook.add(.warning, .app, "The widgets couldn't be updated: \(error.logText)") }
    }

    private static func coverFileName(_ cover: String) -> String {
        SHA256.hash(data: Data(cover.utf8)).prefix(16).map { String(format: "%02x", $0) }.joined() + ".jpg"
    }

    private static func widgetColors(_ tracker: Tracker, isDark: Bool) -> WidgetPage.Look {
        let colors = resolveAppearance(tracker: tracker, options: AppSettings.shared.options, isDark: isDark, dynamicColors: nil).colors
        func color(_ name: String) -> WidgetPage.RGBA? {
            guard let c = colors[name].flatMap(Color.init(hex:))?.resolve(in: EnvironmentValues()) else { return nil }
            return .init(red: Double(c.red), green: Double(c.green), blue: Double(c.blue), opacity: Double(c.opacity))
        }
        return .init(card: color("card"), text: color("text"), muted: color("mutedText"), fill: color("fill"))
    }
}
