import SwiftUI
import VendettaCore

/// Lets the user pick the right chapter from the source's list.
// parity: chapters.match
struct ChapterPicker: View {
    let model: ReaderModel
    let chapter: ReaderChapter
    @State private var query = ""
    @Environment(\.palette) private var palette
    @Environment(\.dismiss) private var dismiss

    private var chapters: [SourceChapter] { chapter.lookup?.chapters ?? [] }
    private var bestMatch: String? {
        if let found = chapter.sourceChapter { return found.id }
        guard let lookup = chapter.lookup else { return nil }
        return switch lookup.result {
        case .found(let index): lookup.chapters[Int(index)].id
        case .unmatched(let bestMatch): bestMatch.map { lookup.chapters[Int($0)].id }
        }
    }

    var body: some View {
        let shown = chapters.filter { query.isEmpty || $0.name.localizedCaseInsensitiveContains(query) }
        NavigationStack {
            ScrollViewReader { proxy in
                ThemedList {
                    SwiftUI.Section {
                        ForEach(shown, id: \.id) { source in
                            Button { model.matchChapter(source, for: chapter) } label: { row(source) }
                                .listRowBackground(palette.group.overlay(palette.text.opacity(source.id == bestMatch ? 0.16 : 0)))
                        }
                    } header: {
                        Text(chapter.link.map { T.reader.chaptersOn(source: $0.sourceName) } ?? T.reader.chaptersOnSource).textCase(nil)
                    }
                }
                .onAppear { if let bestMatch { proxy.scrollTo(bestMatch, anchor: .center) } }
            }
            .searchable(text: $query, placement: .navigationBarDrawer(displayMode: .always))
            .navigationTitle(T.reader.whichOneIs(chapter: chapter.chapter.name))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button(T.common.cancel) { dismiss() } } }
        }
        .foregroundStyle(.primary)
    }

    private func row(_ chapter: SourceChapter) -> some View {
        let age = chapter.releasedAt.map { Date(timeIntervalSince1970: TimeInterval($0)).formatted(.relative(presentation: .numeric).locale(Texts.locale)) }
        let details = [age, chapter.group].compactMap(\.self).joined(separator: " · ")
        return VStack(alignment: .leading, spacing: 2) {
            Text(chapter.name).font(.subheadline.weight(.semibold))
            if !details.isEmpty { Text(details).font(.caption).foregroundStyle(.secondary) }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .contentShape(.rect)
    }
}
