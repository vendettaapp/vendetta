import SwiftUI
import VendettaCore

struct PageScreen: View {
    let tracker: Tracker
    let ref: PageRef
    var isRoot = false
    /// Instead of what the tracker calls it.
    var name: String?
    @State private var model = PageModel()
    @State private var loadedGeneration: Int?
    @State private var isEditing = false
    @State private var editing: PagePart?
    @State private var isArrangeable = false
    @AppStorage private var showsCovers: Bool
    @Environment(AppModel.self) private var app
    @Environment(\.palette) private var palette

    init(tracker: Tracker, ref: PageRef, isRoot: Bool = false, name: String? = nil) {
        (self.tracker, self.ref, self.isRoot, self.name) = (tracker, ref, isRoot, name)
        _showsCovers = AppStorage(wrappedValue: false, "covers \(tracker.id) \(ref.id)")
    }

    /// Pages that are one list, maybe below what it is about, not ones that also have one.
    private var isList: Bool {
        let sections = model.sections.filter { $0.section.placeholder?.isIntro != true }
        guard sections.count == 1, let section = sections.first else { return false }
        return (section.content ?? section.section.placeholder)?.isSeriesList == true
    }

    private var title: String { name ?? model.page?.title ?? ref.title ?? tracker.name }

    /// Strips continue the coloured bar, everything else keeps away from it.
    private var top: CGFloat {
        isRoot && palette.bar != nil && palette.style.heading == .strip && model.sections.first(where: app.shows)?.section.title != nil ? 0 : 16
    }

    var body: some View {
        RefreshingScroll { await load(force: true) } content: {
            if let error = model.error {
                ErrorView(error: error) { await load() }.padding(.top, 120)
            } else {
                SectionStack(sections: model.sections).padding(.bottom, 8).padding(.top, top)
            }
        }
        .scrollDismissesKeyboard(.immediately)
        .themedBackground(palette)
        .modifier(PageTitle(title: title, tracker: tracker, isRoot: isRoot))
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            if isArrangeable { ToolbarItem(placement: .topBarTrailing) { Button(T.page.editPage, systemImage: "slider.horizontal.3") { isEditing = true } } }
            if isList { ToolbarItem(placement: .topBarTrailing) { LayoutMenu(showsCovers: $showsCovers) {} } }
        }
        .environment(\.showsCovers, isList && showsCovers)
        .environment(\.editPage, isRoot ? EditPage(tracker: tracker, ref: ref, open: { isEditing = true }, edit: { editing = $0 }) : nil)
        .sheet(isPresented: $isEditing) { NavigationStack { EditPageScreen(tracker: tracker, ref: ref, isSheet: true) } }
        .sheet(item: $editing) { part in NavigationStack { SectionScreen(tracker: tracker, ref: ref, part: part) { editing = nil } } }
        .onChange(of: app.pageChanges) { withAnimation(.snappy) { model.rearrange(ref, tracker: tracker, core: app.core) } }
        .onChange(of: model.page, initial: true) { isArrangeable = isRoot && model.page != nil && app.core.isPageArrangeable(tracker: tracker.id, page: ref) }
        .task(id: app.generation) {
            // This also runs when returning from another screen, where everything should be as it was.
            if loadedGeneration != nil, loadedGeneration != app.generation { model.reset() }
            loadedGeneration = app.generation
            await load()
        }
    }

    private func load(force: Bool = false) async {
        await model.load(ref, tracker: tracker, core: app.core, force: force)
    }
}

private struct PageTitle: ViewModifier {
    let title: String
    let tracker: Tracker
    let isRoot: Bool
    @Environment(\.palette) private var palette

    func body(content: Content) -> some View {
        if isRoot { content.tabTitle(title, tracker: tracker) } else { content.navigationTitle(title) }
    }
}

struct SectionStack: View {
    let sections: [SectionModel]
    @Environment(AppModel.self) private var app

    var body: some View {
        let shown = sections.filter(app.shows)
        LazyVStack(alignment: .leading, spacing: Sizes.sectionGap) {
            ForEach(shown, id: \.section.id) { SectionView(model: $0, isLast: $0 === shown.last) }
        }
    }
}

private extension AppModel {
    /// Parts of the library hide while there is nothing in them.
    func shows(_ model: SectionModel) -> Bool {
        guard case .series(let set) = model.section.component, let kind = set.library else { return true }
        return library?.rail(kind).isEmpty == false
    }
}

/// The end of a list that goes on: loads when it comes into view.
// parity: page.more
struct MoreView: View {
    let batch: String
    let error: CoreError?
    let load: () async -> Void

    var body: some View {
        if let error {
            ErrorView(error: error, compact: true, retry: load)
        } else {
            ProgressView().frame(maxWidth: .infinity, minHeight: 60).task(id: batch) { await load() }
        }
    }
}
