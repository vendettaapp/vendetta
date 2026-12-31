import SwiftUI
import VendettaCore

/// The tracker's pages, from the settings.
struct PagesScreen: View {
    let tracker: Tracker

    var body: some View {
        ThemedList(tracker.tabs, id: \.id) { tab in
            NavigationLink { EditPageScreen(tracker: tracker, ref: tab.page) } label: { Label(tab.title, systemImage: symbol(tab.icon) ?? "square") }
        }
        .navigationTitle(T.pageEditor.pages)
        .navigationBarTitleDisplayMode(.inline)
    }
}

/// A hidden part of a page, which comes back with a tap.
struct AddPartRow: View {
    let title: String
    let add: () -> Void

    var body: some View {
        Button(action: add) {
            HStack(spacing: 14) {
                Image(systemName: "plus.circle.fill").symbolRenderingMode(.multicolor).font(.title3)
                Text(title).foregroundStyle(Color.primary).frame(maxWidth: .infinity, alignment: .leading)
            }
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(T.common.addNamed(name: title))
    }
}

/// Which sections a page has and in what order. Each opens for more.
// parity: page.edit
struct EditPageScreen: View {
    let tracker: Tracker
    let ref: PageRef
    var isSheet = false
    /// Why there are no sections to edit.
    @State private var loadError: CoreError?
    @State private var error: CoreError?
    @State private var cachedSections = Memoized<Int, [EditableSection]>()
    @State private var isAdding = false
    /// How often a section was added to the page.
    @State private var additionCount = 0
    @State private var editing: EditableSection?
    @State private var confirmsReset = false
    @State private var isLoading = true
    @Environment(AppModel.self) private var app
    @Environment(\.palette) private var palette
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        let parts = cachedSections.value(for: app.pageRevision) { app.core.logErrors { try $0.editableSections(tracker: tracker.id, page: ref) } ?? [] }
        let (shown, hidden) = (parts.filter(\.isVisible), parts.filter { !$0.isVisible })
        return ThemedList {
            SwiftUI.Section {
                // Rows that are added later only get their handles with a new id.
                ForEach(shown, id: \.id) { part in row(part).id("\(part.id) \(additionCount)").moveDisabled(part.isEndless).deleteDisabled(shown.count == 1) }
                    .onMove { from, to in
                        var ids = shown.map(\.id)
                        ids.move(fromOffsets: from, toOffset: to)
                        set(ids)
                    }
                    .onDelete { gone in
                        let removed = gone.map { shown[$0] }
                        set(shown.filter { part in !removed.contains { $0.id == part.id } }.map(\.id))
                    }
            } header: { Text(T.pageEditor.onThePage).muted() } footer: {
                if shown.contains(where: \.isEndless) { Text(T.pageEditor.whatGoesOnWithoutEnd).muted() }
            }
            if !hidden.isEmpty {
                SwiftUI.Section(T.pageEditor.moreFrom(tracker: tracker.site)) {
                    ForEach(hidden, id: \.id) { part in
                        HStack(spacing: 14) {
                            AddPartRow(title: part.title) { set(shown.map(\.id) + [part.id]) }
                            if part.isCustom {
                                RemoveButton(T.common.delete) { update { try app.core.removeSection(tracker: tracker.id, page: ref, section: part.id) } }
                                    .labelStyle(.iconOnly).buttonStyle(.borderless).tint(.red)
                            }
                        }
                    }
                }
            }
            SwiftUI.Section {
                Button(T.pageEditor.addASection) { isAdding = true }
            } footer: { Text(T.pageEditor.aSearchSomethingFromAnother).muted() }
            SwiftUI.Section {
                Button(T.pageEditor.resetPage, role: .destructive) { confirmsReset = true }
                    .confirmationDialog(T.pageEditor.resetThisPage, isPresented: $confirmsReset, titleVisibility: .visible) {
                        Button(T.pageEditor.resetPage, role: .destructive) { update { try app.core.resetPage(tracker: tracker.id, page: ref) } }
                    } message: { Text(T.pageEditor.becomes(tracker: tracker.site)) }
            }
        }
        .environment(\.editMode, .constant(.active))
        .onChange(of: shown.count) { old, new in if new > old { additionCount += 1 } }
        .overlay {
            if parts.isEmpty, let loadError {
                ErrorView(error: loadError) { await load() }.frame(maxWidth: .infinity, maxHeight: .infinity).themedBackground(palette)
            } else if parts.isEmpty, isLoading {
                ProgressView()
            }
        }
        .navigationTitle(ref.title.map { T.pageEditor.editNamed(page: $0) } ?? T.pageEditor.editPage2)
        .navigationBarTitleDisplayMode(.inline)
        .toolbar { if isSheet { ToolbarItem(placement: .confirmationAction) { Button(T.common.done) { dismiss() } } } }
        .sheet(isPresented: $isAdding) { NavigationStack { AddSectionScreen(tracker: tracker, ref: ref) } }
        .sheet(item: $editing) { part in NavigationStack { SectionScreen(tracker: tracker, ref: ref, part: part) { editing = nil } } }
        .alert(for: $error)
        .task {
            // It may never have been opened.
            if parts.isEmpty { await load() }
            isLoading = false
        }
    }

    private func load() async {
        do {
            _ = try await app.core.fetchPage(tracker: tracker.id, page: ref)
            loadError = nil
            app.pageChanged()
        } catch { if !error.isCancellation { loadError = error.core } }
    }
    private func row(_ part: EditableSection) -> some View {
        HStack {
            VStack(alignment: .leading, spacing: Sizes.lines) {
                Text(part.title).lineLimit(1)
                if part.isEmpty { Text(T.library.nothingHereYet).font(.footnote).muted() }
            }
            Spacer()
            Button(T.pageEditor.editNamed(page: part.title), systemImage: "pencil") { editing = part }
                .labelStyle(.iconOnly).buttonStyle(.borderless).frame(minWidth: 32, minHeight: 32).expandHitArea(32)
        }
    }
    private func set(_ ids: [String]) { update { try app.core.setVisibleSections(tracker: tracker.id, page: ref, shown: ids) } }
    private func update(_ change: () throws -> Void) {
        do { try change() } catch { self.error = error.core }
        withAnimation { app.pageChanged() }
    }
}
