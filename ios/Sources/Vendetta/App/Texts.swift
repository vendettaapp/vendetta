import Foundation
import os
import VendettaCore

/// What `T` says, in the language that the user chose. See docs/TEXTS.md.
// parity: settings.language
nonisolated enum Texts {
    private struct LocalizedTexts { var language = "en", texts: [String] = [], locale = Locale.current }
    private static let current = OSAllocatedUnfairLock(initialState: read())
    /// Views that show a text draw themselves again when the language changes.
    private static let observable = ObservableTexts()

    static func get(_ index: Int) -> String {
        observable.seen()
        return current.withLock { $0.texts[index] }
    }
    static func get(_ index: Int, _ count: (some BinaryInteger)?, _ values: [String: String]) -> String {
        var text = get(index)
        if let count {
            let forms = text.split(separator: "\u{1f}", omittingEmptySubsequences: false)
            text = String(forms[min(Int(pluralForm(count: UInt64(clamping: count))), forms.count - 1)])
        }
        // In one go, because a title may have braces as well.
        var full = "", rest = text[...]
        while let start = rest.firstIndex(of: "{"), let end = rest[start...].firstIndex(of: "}") {
            full += rest[..<start]
            full += values[String(rest[rest.index(after: start)..<end])] ?? String(rest[start...end])
            rest = rest[rest.index(after: end)...]
        }
        return full + rest
    }

    /// For dates, numbers and names of languages, so that they are in the same language as the texts around them.
    /// 1.2k, with the small k that sites write.
    static func short(_ count: some BinaryInteger) -> String { short(Double(count)) }
    static func short(_ count: Double) -> String {
        count.formatted(.number.notation(.compactName).locale(locale)).replacing("K", with: "k")
    }

    /// A text that the core gave by itself, drawn again when the language changes like all others.
    static func observed(_ text: String) -> String {
        observable.seen()
        return text
    }

    static var locale: Locale {
        observable.seen()
        return current.withLock { $0.locale }
    }
    static func number(_ number: some BinaryInteger) -> String { Int64(clamping: number).formatted(.number.locale(locale)) }
    static func list(_ items: [String]) -> String { items.formatted(.list(type: .and).locale(locale)) }

    /// One after the other. Chinese and Japanese have no space between them.
    static func joinSentences(_ all: String?...) -> String {
        all.compactMap(\.self).joined(separator: ["zh", "ja"].contains(locale.language.languageCode?.identifier) ? "" : " ")
    }

    /// Asks the core again, which knows what was chosen.
    static func reload() {
        guard currentLanguage() != current.withLock({ $0.language }) else { return }
        observable.change { current.withLock { $0 = read() } }
    }
    private static func read() -> LocalizedTexts {
        let language = currentLanguage()
        var locale = Locale.current
        let own = Locale.Language(identifier: language)
        if own.languageCode != locale.language.languageCode || own.script != nil && own.script != locale.language.script {
            // The way the user's region writes dates stays.
            var parts = Locale.Components(locale: locale)
            parts.languageComponents = Locale.Language.Components(identifier: language)
            locale = Locale(components: parts)
        }
        return LocalizedTexts(language: language, texts: localizedTexts(), locale: locale)
    }
}

private nonisolated final class ObservableTexts: Observable, Sendable {
    private let registrar = ObservationRegistrar()
    /// Only stands for what changes.
    private var texts: Int { 0 }
    func seen() { registrar.access(self, keyPath: \.texts) }
    func change(_ work: () -> Void) { registrar.withMutation(of: self, keyPath: \.texts, work) }
}

nonisolated extension Date {
    func text(date: FormatStyle.DateStyle, time: FormatStyle.TimeStyle) -> String {
        formatted(FormatStyle(date: date, time: time, locale: Texts.locale))
    }
}
