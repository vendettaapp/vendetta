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
            // The core has the preferred ones first, in their order.
            let preferred = rules.filter { $0.choice == .prefer }, others = rules.filter { $0.choice != .prefer }
            if !preferred.isEmpty {
                SwiftUI.Section {
                    ForEach(preferred, id: \.group, content: row)
                        // parity: chapters.group-order
                        .onMove { from, to in
                            var names = preferred.map(\.group)
                            names.move(fromOffsets: from, toOffset: to)
                            app.core.showErrors { try $0.reorderPreferredGroups(groups: names) }
                            load()
                        }
                        .onDelete { remove(preferred, $0) }
                } header: { Text(T.chapterOptions.preferred).muted() } footer: { Text(T.chapterOptions.preferredOrder).muted() }
            }
            SwiftUI.Section {
                ForEach(others, id: \.group, content: row).onDelete { remove(others, $0) }
                Button(T.chapterOptions.addGroup, systemImage: "plus") { isNaming = true }
            } footer: {
                Text(T.chapterOptions.countsForEverySeriesA).muted()
            }
        }
        .navigationTitle(T.chapterOptions.groups)
        .navigationBarTitleDisplayMode(.inline)
        .toolbar { if !rules.isEmpty { EditButton() } }
        .namePrompt(T.chapterOptions.addGroup2, isPresented: $isNaming, name: $name) { set(.hide, for: $0) }
        .onAppear(perform: load)
    }

    private func row(_ rule: GroupRule) -> some View {
        Picker(rule.group, selection: Binding(get: { rule.choice }, set: { set($0, for: rule.group) })) {
            Text(T.chapterOptions.preferred).tag(GroupChoice.prefer)
            Text(T.chapterOptions.hidden).tag(GroupChoice.hide)
        }
    }
    private func remove(_ rules: [GroupRule], _ scopes: IndexSet) { scopes.map { rules[$0].group }.forEach { set(nil, for: $0) } }
    private func load() { rules = app.core.logErrors { try $0.groupRules(tracker: tracker.id, series: nil) } ?? [] }
    private func set(_ choice: GroupChoice?, for group: String) {
        app.core.showErrors { try $0.setGroupRule(tracker: tracker.id, series: nil, group: group, choice: choice) }
        load()
    }
}
