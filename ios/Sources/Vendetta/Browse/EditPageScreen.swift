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

/// Which sections a page has and in what order. Each opens for more.
// parity: page.edit
struct EditPageScreen: View {
    let tracker: Tracker
    let ref: PageRef
    var isSheet = false
    @State private var error: CoreError?
    @State private var known = Remembered<Int, [PagePart]>()
    @State private var isAdding = false
    /// How often a row came in.
    @State private var additions = 0
    @State private var editing: PagePart?
    @State private var asks = false
    @State private var isLoading = true
    @Environment(AppModel.self) private var app
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        let parts = known.value(for: app.pageChanges) { (try? app.core.pageParts(tracker: tracker.id, page: ref)) ?? [] }
        let (shown, hidden) = (parts.filter(\.isShown), parts.filter { !$0.isShown })
        return ThemedList {
            SwiftUI.Section {
                // Rows that come in later don't get their handles without a new name.
                ForEach(shown, id: \.id) { part in row(part).id("\(part.id) \(additions)").moveDisabled(part.isEndless).deleteDisabled(shown.count == 1) }
                    .onMove { from, to in
                        var ids = shown.map(\.id)
                        ids.move(fromOffsets: from, toOffset: to)
                        set(ids)
                    }
                    .onDelete { gone in
                        let removed = gone.map { shown[$0] }
                        set(shown.filter { part in !removed.contains { $0.id == part.id } }.map(\.id))
                    }
            } header: { Text(T.pageEditor.onThePage) } footer: {
                if shown.contains(where: \.isEndless) { Text(T.pageEditor.whatGoesOnWithoutEnd) }
            }
            if !hidden.isEmpty {
                SwiftUI.Section(T.pageEditor.moreFrom(tracker: tracker.site)) {
                    ForEach(hidden, id: \.id) { part in
                        HStack(spacing: 14) {
                            Button { set(shown.map(\.id) + [part.id]) } label: {
                                HStack(spacing: 14) {
                                    Image(systemName: "plus.circle.fill").symbolRenderingMode(.multicolor).font(.title3)
                                    Text(part.title).foregroundStyle(Color.primary).frame(maxWidth: .infinity, alignment: .leading)
                                }
                                .contentShape(.rect)
                            }
                            .buttonStyle(.plain)
                            .accessibilityLabel(T.common.addNamed(name: part.title))
                            if part.isOwn {
                                Button(T.common.delete, systemImage: "trash", role: .destructive) { attempt { try app.core.removeSection(tracker: tracker.id, page: ref, section: part.id) } }
                                    .labelStyle(.iconOnly).buttonStyle(.borderless).tint(.red)
                            }
                        }
                    }
                }
            }
            SwiftUI.Section {
                Button(T.pageEditor.addASection) { isAdding = true }
            } footer: { Text(T.pageEditor.aSearchSomethingFromAnother) }
            SwiftUI.Section {
                Button(T.pageEditor.resetPage, role: .destructive) { asks = true }
                    .confirmationDialog(T.pageEditor.resetThisPage, isPresented: $asks, titleVisibility: .visible) {
                        Button(T.pageEditor.resetPage, role: .destructive) { attempt { try app.core.resetPage(tracker: tracker.id, page: ref) } }
                    } message: { Text(T.pageEditor.becomes(tracker: tracker.site)) }
            }
        }
        .environment(\.editMode, .constant(.active))
        .onChange(of: shown.count) { old, new in if new > old { additions += 1 } }
        .overlay { if parts.isEmpty, isLoading { ProgressView() } }
        .navigationTitle(ref.title.map { T.pageEditor.editNamed(page: $0) } ?? T.pageEditor.editPage2)
        .navigationBarTitleDisplayMode(.inline)
        .toolbar { if isSheet { ToolbarItem(placement: .confirmationAction) { Button(T.common.done) { dismiss() } } } }
        .sheet(isPresented: $isAdding) { NavigationStack { AddSectionScreen(tracker: tracker, ref: ref) } }
        .sheet(item: $editing) { part in NavigationStack { SectionScreen(tracker: tracker, ref: ref, part: part) { editing = nil } } }
        .alert(for: $error)
        .task {
            // It may never have been opened.
            if parts.isEmpty, (try? await app.core.page(tracker: tracker.id, page: ref)) != nil { app.pageChanged() }
            isLoading = false
        }
    }

    private func row(_ part: PagePart) -> some View {
        HStack {
            Text(part.title).lineLimit(1)
            Spacer()
            Button(T.pageEditor.editNamed(page: part.title), systemImage: "pencil") { editing = part }
                .labelStyle(.iconOnly).buttonStyle(.borderless).frame(minWidth: 32, minHeight: 32).contentShape(.rect)
        }
    }
    private func set(_ ids: [String]) { attempt { try app.core.setPageParts(tracker: tracker.id, page: ref, shown: ids) } }
    private func attempt(_ change: () throws -> Void) {
        do { try change() } catch { self.error = error.core }
        withAnimation { app.pageChanged() }
    }
}
