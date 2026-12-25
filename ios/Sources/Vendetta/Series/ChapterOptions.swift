import SwiftUI
import VendettaCore

/// What the chapter list shows, and who the user likes to read it from.
// parity: chapters.options, chapters.missing
struct ChapterOptionsSheet: View {
    let tracker: String
    let series: String
    let chapters: [Chapter]
    @Binding var filter: ChapterFilter
    let changed: () -> Void
    /// Where reading goes on.
    let next: String?
    let go: (String) -> Void
    @State private var wanted = ""
    @State private var rules: [GroupRule] = []
    @Environment(AppSettings.self) private var settings
    @Environment(AppModel.self) private var app
    @Environment(\.dismiss) private var dismiss
    @Environment(\.palette) private var palette

    var body: some View {
        @Bindable var settings = settings
        let groups = Dictionary(grouping: chapters.flatMap { Set($0.uploads.flatMap(\.groups).map(\.name)) }, by: \.self).mapValues(\.count)
        NavigationStack {
            ThemedList {
                SwiftUI.Section {
                    HStack {
                        TextField(T.chapterOptions.goToChapter, text: $wanted, prompt: Text(T.chapterOptions.goToChapterByNumber)).submitLabel(.go).onSubmit { found.map(open) }.autocorrectionDisabled()
                        if !wanted.isEmpty { Button(T.chapterOptions.go) { found.map(open) }.fontWeight(.semibold).buttonStyle(.borderless).disabled(found == nil) }
                    }
                    if let next { Button(T.chapterOptions.goToWhereYouAre) { open(next) } }
                }
                SwiftUI.Section {
                    Picker(T.chapterOptions.show, selection: $filter) { ForEach(chapterFilters(), id: \.self) { Text(Texts.said($0.label())).tag($0) } }
                    Toggle(T.chapterOptions.markMissingChapters, isOn: $settings.options.showsMissing)
                    Toggle(T.chapterOptions.showGroups, isOn: $settings.options.showsGroups)
                }
                if !groups.isEmpty {
                    SwiftUI.Section {
                        ForEach(groups.keys.sorted { (groups[$0]!, $1) > (groups[$1]!, $0) }, id: \.self) { group in
                            Picker(selection: Binding(get: { groupStanding(rules: rules, group: group) }, set: { set($0, for: group) })) {
                                Text(T.chapterOptions.show).tag(GroupStanding.show)
                                SwiftUI.Section(T.chapterOptions.thisSeries) {
                                    Text(T.chapterOptions.prefer).tag(GroupStanding.prefer)
                                    Text(T.common.hide).tag(GroupStanding.hide)
                                }
                                SwiftUI.Section(T.chapterOptions.allSeries) {
                                    Text(T.chapterOptions.preferEverywhere).tag(GroupStanding.preferEverywhere)
                                    Text(T.chapterOptions.hideEverywhere).tag(GroupStanding.hideEverywhere)
                                }
                            } label: {
                                Text(group)
                                Text(T.counts.chapters(groups[group]!))
                            }
                        }
                    } header: {
                        Text(T.chapterOptions.groups)
                    } footer: {
                        Text(T.chapterOptions.chaptersThatOnlyHiddenGroups)
                    }
                }
            }
            .navigationTitle(T.chapterOptions.chapters)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button(T.common.done) { dismiss() } } }
        }
        .tint(palette.link)
        .solidSheet()
        .onAppear(perform: load)
    }

    private var found: String? { findChapter(chapters: chapters, text: wanted) }
    private func open(_ chapter: String) {
        dismiss()
        go(chapter)
    }

    private func load() { rules = (try? app.core.groupRules(tracker: tracker, series: series)) ?? [] }
    private func set(_ standing: GroupStanding, for group: String) {
        app.core.attempt { try $0.setGroupStanding(tracker: tracker, series: series, group: group, standing: standing) }
        load()
        changed()
    }
}
