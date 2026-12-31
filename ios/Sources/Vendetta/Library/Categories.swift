import SwiftUI
import VendettaCore

/// Puts series into categories.
// parity: series.categories
struct CategoryPicker: View {
    let library: LibraryModel
    let series: [String]
    @State private var name = ""
    @State private var isNaming = false
    @Environment(\.dismiss) private var dismiss
    @Environment(\.palette) private var palette

    var body: some View {
        NavigationStack {
            ThemedList {
                ForEach(library.categories, id: \.name) { category in
                    let count = series.count { category.series.contains($0) }
                    Button { library.setCategoryMembership(series, category.name, member: count < series.count) } label: {
                        HStack {
                            Text(category.name).foregroundStyle(palette.text)
                            Spacer()
                            Image(systemName: count == 0 ? "circle" : count == series.count ? "checkmark.circle.fill" : "minus.circle.fill")
                                .foregroundStyle(count == 0 ? palette.muted.opacity(0.5) : palette.mark)
                        }
                        .contentShape(.rect)
                    }
                    .buttonStyle(.plain)
                    .accessibilityValue(count == 0 ? T.categories.notInIt : count == series.count ? T.categories.inIt : T.categories.someAreInIt)
                }
                Button(T.categories.newCategory, systemImage: "plus") { isNaming = true }
            }
            .navigationTitle(series.count == 1 ? T.categories.categories : T.categories.ofSeries(series.count))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button(T.common.done) { dismiss() } } }
            .namePrompt(T.categories.newCategory2, isPresented: $isNaming, name: $name) { name in
                // If there is one with this name, it is the one that was meant.
                if !library.categories.contains(where: { $0.name == name }) { library.addCategory(name) }
                library.setCategoryMembership(series, name, member: true)
            }
        }
        .tint(palette.link)
        .opaqueSheet()
    }
}

/// Adds, renames, sorts and removes categories, and chooses which shelves the library shows.
// parity: library.categories, library.shelf-choice
struct CategoriesScreen: View {
    let library: LibraryModel
    @State private var name = ""
    @State private var isNaming = false
    @State private var shelves: [ShelfSetting] = []
    @State private var readyShelves: [String] = []
    @Environment(AppModel.self) private var app
    @Environment(AppSettings.self) private var settings

    var body: some View {
        ThemedList {
            SwiftUI.Section {
                ForEach(library.categories, id: \.name) { category in
                    NavigationLink { CategoryScreen(library: library, category: category) } label: {
                        LabeledContent {
                            HStack(spacing: 8) {
                                if let symbol = category.rule.symbol { Image(systemName: symbol).imageScale(.small).accessibilityLabel(Texts.observed(category.rule.label())) }
                                Text(Texts.number(category.series.count))
                            }
                        } label: { Text(category.name) }
                    }
                }
                .onMove { from, to in
                    var names = library.categories.map(\.name)
                    names.move(fromOffsets: from, toOffset: to)
                    library.reorderCategories(names)
                }
                .onDelete { places in
                    let picked = places.map { library.categories[$0] }
                    Task { for category in picked where await category.authenticateIfLocked(T.lock.changeCategory) { library.removeCategory(category.name) } }
                }
                Button(T.categories.newCategory, systemImage: "plus") {
                    name = ""
                    isNaming = true
                }
            } header: { Text(T.categories.categories).muted() } footer: {
                Text(T.categories.categoriesStayOnThisDevice).muted()
            }
            if !shelves.isEmpty {
                SwiftUI.Section {
                    ForEach(shelves, id: \.shelf) { one in Toggle(one.title, isOn: Binding(get: { one.isVisible }, set: { show(one.shelf, $0) })) }
                } header: { Text(T.categories.shownShelves).muted() } footer: { Text(T.categories.shownShelvesText).muted() }
            }
            // parity: library.ready-shelves
            if !readyShelves.isEmpty {
                SwiftUI.Section {
                    ForEach(readyShelves, id: \.self) { name in Button(name, systemImage: "plus") { add(name) } }
                } header: { Text(T.categories.readyShelves).muted() } footer: { Text(T.categories.readyShelvesText).muted() }
            }
        }
        .task(id: "\(library.revision) \(settings.revision)") {
            shelves = app.core.logErrors { try $0.shelfSettings(tracker: library.tracker) } ?? []
            readyShelves = app.core.logErrors { try $0.readyLibraryShelves(tracker: library.tracker) } ?? []
        }
        .shrinkingTitle(T.categories.categoriesAndShelves)
        .toolbar { if !library.categories.isEmpty { EditButton() } }
        .namePrompt(T.categories.newCategory2, isPresented: $isNaming, name: $name, done: library.addCategory)
    }

    private func show(_ shelf: LibraryShelf, _ isVisible: Bool) {
        app.core.showErrors { try $0.setShelfVisible(tracker: library.tracker, shelf: shelf, isVisible: isVisible) }
        settings.reload()
    }
    private func add(_ shelf: String) {
        app.core.showErrors { try $0.addReadyLibraryShelf(tracker: library.tracker, name: shelf) }
        settings.reload()
    }
}

extension CategoryRule {
    var symbol: String? {
        switch self {
        case .shown: nil
        case .hidden: "eye.slash"
        case .locked: "lock.fill"
        }
    }
}
extension SeriesCategory {
    /// A locked one asks first.
    func authenticateIfLocked(_ reason: (String) -> String) async -> Bool { rule == .locked ? await AppLock.shared.authenticate(reason(name)) : true }
}

/// The name of a category, where its series can be seen, and what happens with their new chapters.
// parity: library.hidden-categories
private struct CategoryScreen: View {
    let library: LibraryModel
    @State var category: SeriesCategory
    @State private var name: String
    @Environment(AppModel.self) private var app

    init(library: LibraryModel, category: SeriesCategory) {
        self.library = library
        _category = State(initialValue: category)
        _name = State(initialValue: category.name)
    }

    var body: some View {
        SettingsForm(kind: .category(category.name), tracker: app.trackers.first { $0.id == library.tracker }) {
            SwiftUI.Section(T.categories.name) { TextField(T.categories.name, text: $name).onSubmit(rename).submitLabel(.done) }
            SwiftUI.Section {
                Picker(T.categories.showSeries, selection: Binding(get: { category.rule }, set: change)) {
                    ForEach(CategoryRule.allCases, id: \.self) { Text(Texts.observed($0.label())) }
                }
                .pickerStyle(.inline).labelsHidden()
            } header: { Text(T.categories.showSeries).muted() } footer: { Text(T.categories.rulesText).muted() }
        } more: {}
        .navigationTitle(category.name)
        .navigationBarTitleDisplayMode(.inline)
        .onDisappear(perform: rename)
    }

    private func change(_ rule: CategoryRule) {
        Task {
            if rule == .locked, !AppLock.shared.canLock() { return }
            guard await category.authenticateIfLocked(T.lock.changeCategory) else { return }
            library.setRule(rule, of: category.name)
            category.rule = rule
        }
    }
    private func rename() {
        let new = name.trimmingCharacters(in: .whitespacesAndNewlines)
        // It may have been removed meanwhile.
        guard !new.isEmpty, new != category.name, library.categories.contains(where: { $0.name == category.name }) else { return name = category.name }
        if library.renameCategory(category.name, to: new) { category.name = new } else { name = category.name }
    }
}
