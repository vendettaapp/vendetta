import SwiftUI
import VendettaCore

/// What the chapter list shows, and the preferred groups.
// parity: chapters.options, chapters.missing
struct ChapterOptionsSheet: View {
    @Bindable var model: ChapterListModel
    @State private var wanted = ""
    @State private var rules: [GroupRule] = []
    @Environment(AppSettings.self) private var settings
    @Environment(AppModel.self) private var app
    @Environment(\.dismiss) private var dismiss
    @Environment(\.palette) private var palette

    var body: some View {
        @Bindable var settings = settings
        let groups = Dictionary(grouping: (model.chapters ?? []).flatMap { Set($0.uploads.flatMap(\.groups).map(\.name)) }, by: \.self).mapValues(\.count)
        NavigationStack {
            ThemedList {
                SwiftUI.Section {
                    HStack {
                        TextField(T.chapterOptions.goToChapter, text: $wanted, prompt: Text(T.chapterOptions.goToChapterByNumber)).submitLabel(.go).onSubmit { found.map(open) }.autocorrectionDisabled()
                        if !wanted.isEmpty { Button(T.chapterOptions.go) { found.map(open) }.fontWeight(.semibold).buttonStyle(.borderless).disabled(found == nil) }
                    }
                    if let next = model.listed?.content.resume { Button(T.chapterOptions.goToWhereYouAre) { open(next.id) } }
                }
                SwiftUI.Section {
                    if case .multiSelect(_, let title, let options, let canExclude) = chapterFilter() {
                        OptionChips(title: title, options: options, canExclude: canExclude, value: $model.options.chapterFilter)
                    }
                    Picker(T.library.sortBy2, selection: $model.options.chapterSort) { ForEach(ChapterSort.allCases, id: \.self) { Text(Texts.observed($0.label())).tag($0) } }
                    if model.listed?.content.hasVolumes == true, model.options.chapterSort == .number { Toggle(T.chapterOptions.groupByVolume, isOn: $model.options.groupsByVolume) }
                    if model.listed?.content.hasIgnoredGaps == true { Button(T.chapterOptions.showIgnoredGaps, action: model.resetIgnoredGaps) }
                    if model.options != settings.options.chapterList {
                        Button(T.chapterOptions.useForAll) {
                            let options = model.options
                            settings.options.chapterList = options
                            // Equal to the choice for all series, so the series follows that one from now on.
                            model.options = options
                        }
                    }
                } header: {
                    Text(T.chapterOptions.thisSeries)
                } footer: {
                    Text(T.chapterOptions.filterText)
                }
                SwiftUI.Section(T.chapterOptions.allSeries) {
                    Toggle(T.chapterOptions.markMissingChapters, isOn: $settings.options.showsMissingChapters)
                    Toggle(T.chapterOptions.showGroups, isOn: $settings.options.showsGroups)
                }
                if !groups.isEmpty {
                    SwiftUI.Section {
                        ForEach(groups.keys.sorted { (groups[$0]!, $1) > (groups[$1]!, $0) }, id: \.self) { group in
                            Picker(selection: Binding(get: { groupSetting(rules: rules, group: group) }, set: { set($0, for: group) })) {
                                Text(T.chapterOptions.show).tag(GroupSetting.show)
                                SwiftUI.Section(T.chapterOptions.thisSeries) {
                                    Text(T.chapterOptions.prefer).tag(GroupSetting.prefer)
                                    Text(T.common.hide).tag(GroupSetting.hide)
                                }
                                SwiftUI.Section(T.chapterOptions.allSeries) {
                                    Text(T.chapterOptions.preferEverywhere).tag(GroupSetting.preferEverywhere)
                                    Text(T.chapterOptions.hideEverywhere).tag(GroupSetting.hideEverywhere)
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
        .opaqueSheet()
        .onAppear(perform: load)
    }

    private var found: String? { findChapter(chapters: model.chapters ?? [], text: wanted) }
    private func open(_ chapter: String) {
        dismiss()
        Task {
            // The sheet has to be gone.
            try? await Task.sleep(for: .seconds(0.4))
            model.scrollTo(chapter)
        }
    }

    private func load() { rules = app.core.logErrors { try $0.groupRules(tracker: model.tracker, series: model.item.id) } ?? [] }
    private func set(_ standing: GroupSetting, for group: String) {
        app.core.showErrors { try $0.setGroupSetting(tracker: model.tracker, series: model.item.id, group: group, standing: standing) }
        load()
        model.groupSettingsChanged()
    }
}
