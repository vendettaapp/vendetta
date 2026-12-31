import SwiftUI
import VendettaCore

struct PageScreen: View {
    let tracker: Tracker
    let ref: PageRef
    var isRoot = false
    /// Instead of what the tracker calls it.
    var name: String?
    @State private var model = PageModel()
    @State private var loadedRevision: Int?
    @State private var isEditing = false
    @State private var editing: EditableSection?
    @State private var isArrangeable = false
    @State private var isFollowed = false
    @State private var pin: ListPin?
    /// Between the bars.
    @State private var height: CGFloat = 0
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

    /// Whether the page only says something, maybe with buttons below. This goes in the middle of the screen.
    // parity: page.centered
    private var isMessage: Bool {
        let shown = model.sections.filter(app.shows)
        return shown.first?.section.component?.isPageText == true && shown.dropFirst().allSatisfy { $0.section.component?.isButtons == true }
    }

    /// Strips continue the colored bar, everything else keeps away from it.
    private var top: CGFloat {
        isRoot && palette.bar != nil && palette.style.heading == .strip && model.sections.first(where: app.shows)?.section.title != nil ? 0 : 16
    }

    var body: some View {
        RefreshingScroll { await load(force: true) } content: {
            if let error = model.error {
                ErrorView(error: error) { await load() }.padding(.top, 120)
            } else {
                let isMessage = isMessage
                if let old = model.outdatedContent { OutdatedNotice(error: old.error, loadedAt: old.since) { await load(force: true) }.padding(.top, 12) }
                SectionStack(sections: model.sections, isMessage: isMessage).padding(.bottom, isMessage ? 60 : 8).padding(.top, isMessage ? 0 : model.outdatedContent == nil ? top : 12)
                    .frame(minHeight: isMessage ? height : nil)
            }
        }
        .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { height = $0 }
        .scrollDismissesKeyboard(.immediately)
        .themedBackground(palette)
        .modifier(PageTitle(title: title, tracker: tracker, isRoot: isRoot))
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            if isArrangeable { ToolbarItem(placement: .topBarTrailing) { Button(T.page.editPage, systemImage: "slider.horizontal.3") { isEditing = true } } }
            if model.page?.follow != nil { ToolbarItem(placement: .topBarTrailing) { FollowButton(isFollowed: isFollowed, change: follow) } }
            if isList { ToolbarItem(placement: .topBarTrailing) { LayoutMenu(showsCovers: $showsCovers) {
                // parity: page.pin
                if let pin {
                    Toggle(T.page.showOn(page: pin.pageTitle), systemImage: "pin", isOn: Binding(get: { pin.isPinned }, set: { isOn in
                        app.core.showErrors { try $0.setListPinned(tracker: tracker.id, page: ref, isPinned: isOn) }
                        app.pageChanged()
                    }))
                }
                HiddenButton(items: model.sections.flatMap(\.hidden), isInMenu: true)
            } } }
        }
        .environment(\.showsCovers, isList && showsCovers)
        .environment(\.pageEditing, isRoot ? PageEditing(tracker: tracker, ref: ref, open: { isEditing = true }, edit: { editing = $0 }) : nil)
        .sheet(isPresented: $isEditing) { NavigationStack { EditPageScreen(tracker: tracker, ref: ref, isSheet: true) } }
        .sheet(item: $editing) { part in NavigationStack { SectionScreen(tracker: tracker, ref: ref, part: part) { editing = nil } } }
        .onChange(of: app.pageRevision) {
            withAnimation(.snappy) { model.applyLayout(ref, tracker: tracker, core: app.core) }
            loadPin()
        }
        .onChange(of: model.page != nil, initial: true) { loadPin() }
        .onChange(of: model.page, initial: true) { isArrangeable = isRoot && model.page != nil && app.core.canEditPage(tracker: tracker.id, page: ref) }
        .onChange(of: model.page?.follow, initial: true) { isFollowed = model.page?.follow != nil && app.core.logErrors({ try $0.isFollowing(tracker: tracker.id, page: ref) }) == true }
        .task(id: app.contentRevision) {
            // This also runs when returning from another screen, where everything should be as it was.
            if loadedRevision != nil, loadedRevision != app.contentRevision { model.reset() }
            loadedRevision = app.contentRevision
            await load()
        }
    }

    private func loadPin() { pin = model.page == nil ? nil : app.core.logErrors { try $0.listPin(tracker: tracker.id, page: ref) } }
    private func follow() {
        if app.core.showErrors({ try $0.setFollowing(tracker: tracker.id, page: ref, follows: !isFollowed) }) != nil { isFollowed.toggle() }
    }

    private func load(force: Bool = false) async {
        await model.load(ref, tracker: tracker, core: app.core, force: force)
    }
}

/// On the page of an author.
// parity: page.follow
private struct FollowButton: View {
    let isFollowed: Bool
    let change: () -> Void

    var body: some View {
        Button(isFollowed ? T.page.following : T.page.follow, action: change)
            .accessibilityAddTraits(isFollowed ? .isSelected : [])
            .sensoryFeedback(.selection, trigger: isFollowed)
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
    var isMessage = false
    @Environment(AppModel.self) private var app

    var body: some View {
        let shown = sections.filter(app.shows)
        // The system already leaves much room around a message.
        LazyVStack(alignment: .leading, spacing: isMessage ? -20 : Sizes.sectionGap) {
            ForEach(shown, id: \.section.id) { SectionView(model: $0, isLast: $0 === shown.last) }
        }
        .background { HiddenSections(sections: sections) }
    }
}

/// Loads the sections that don't show, as they do as soon as something is in them.
struct HiddenSections: View {
    let sections: [SectionModel]
    @Environment(AppModel.self) private var app

    var body: some View {
        ForEach(sections.filter { $0.section.component == nil && !app.shows($0) }, id: \.section.id) { model in
            Color.clear.task(id: ObjectIdentifier(model)) { await model.load() }
        }
    }
}

extension AppModel {
    /// Parts of the library hide while there is nothing in them, and people when there are none, or until it is known that there are.
    func shows(_ model: SectionModel) -> Bool {
        if case .people(let set)? = model.content ?? (model.error == nil ? model.section.placeholder : nil), set.items.isEmpty { return false }
        guard case .series(let set) = model.section.component, let kind = set.library else { return true }
        return library?.rail(kind).isEmpty == false
    }
}

/// The end of a list that goes on: loads when it comes into view.
// parity: page.more
struct MoreView: View {
    let batch: String
    let isLoading: Bool
    let error: CoreError?
    let load: () async -> Void
    /// Pages make this view long before it can be seen, and all batches would come one after the other.
    @State private var isNear = false

    private struct Wanted: Equatable {
        let batch: String
        let isNear: Bool
        /// While something else loads, the next batch has to wait for it.
        let isLoading: Bool
    }

    var body: some View {
        if let error {
            ErrorView(error: error, compact: true, retry: load)
        } else {
            ProgressView().frame(maxWidth: .infinity, minHeight: 60)
                .onGeometryChange(for: Bool.self) { place in
                    // Less than a screen away.
                    place.bounds(of: .scrollView(axis: .vertical)).map { $0.maxY > -$0.height } ?? true
                } action: { isNear = $0 }
                .onChange(of: Wanted(batch: batch, isNear: isNear, isLoading: isLoading), initial: true) { _, new in
                    if new.isNear, !new.isLoading { Task { await load() } }
                }
        }
    }
}
