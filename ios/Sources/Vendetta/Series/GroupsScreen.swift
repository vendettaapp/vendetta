import SwiftUI
import VendettaCore

/// The groups that are preferred or hidden for every series.
// parity: chapters.groups
struct GroupsScreen: View {
    let tracker: Tracker
    @State private var rules: [GroupRule] = []
    @State private var name = ""
    @State private var isNaming = false
    @Environment(AppModel.self) private var app

    var body: some View {
        ThemedList {
            SwiftUI.Section {
                ForEach(rules, id: \.group) { rule in
                    Picker(rule.group, selection: Binding(get: { rule.choice }, set: { set($0, for: rule.group) })) {
                        Text(T.chapterOptions.preferred).tag(GroupChoice.prefer)
                        Text(T.chapterOptions.hidden).tag(GroupChoice.hide)
                    }
                }
                .onDelete { $0.map { rules[$0].group }.forEach { set(nil, for: $0) } }
                Button(T.chapterOptions.addGroup, systemImage: "plus") { isNaming = true }
            } footer: {
                Text(T.chapterOptions.countsForEverySeriesA)
            }
        }
        .navigationTitle(T.chapterOptions.groups)
        .navigationBarTitleDisplayMode(.inline)
        .naming(T.chapterOptions.addGroup2, isPresented: $isNaming, name: $name) { set(.hide, for: $0) }
        .onAppear(perform: load)
    }

    private func load() { rules = (try? app.core.groupRules(tracker: tracker.id, series: nil)) ?? [] }
    private func set(_ choice: GroupChoice?, for group: String) {
        app.core.attempt { try $0.setGroupRule(tracker: tracker.id, series: nil, group: group, choice: choice) }
        load()
    }
}
