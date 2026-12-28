import SwiftUI
import VendettaCore

/// Which languages' sources to show. Some extensions bring one source for each of a hundred languages.
enum SourceLanguages {
    static var selected: Set<String> {
        let own = AppSettings.shared.sourceLanguages
        return Set(own.isEmpty ? ["en", Locale.current.language.languageCode?.identifier ?? "en"] : own)
    }
    static func shows(_ language: String) -> Bool { language == "all" || selected.contains(language) }
    static func name(_ code: String) -> String {
        code == "all" ? T.everything.multilingual : Texts.locale.localizedString(forIdentifier: code) ?? code
    }
}

struct LanguagesScreen: View {
    let all: Set<String>

    var body: some View {
        let picked = SourceLanguages.selected
        ThemedList(all.union(picked).sorted { SourceLanguages.name($0).localizedCompare(SourceLanguages.name($1)) == .orderedAscending }, id: \.self) { code in
            Toggle(SourceLanguages.name(code), isOn: Binding(
                get: { picked.contains(code) },
                set: { AppSettings.shared.options.sourceLanguages = ($0 ? picked.union([code]) : picked.subtracting([code])).sorted() }
            ))
        }
        .navigationTitle(T.sources.languages)
        .navigationBarTitleDisplayMode(.inline)
    }
}
