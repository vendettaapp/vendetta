import SwiftUI
import VendettaCore

/// The page that a section stands on, for changing it from there.
struct EditPage {
    let tracker: Tracker
    let ref: PageRef
    let open: () -> Void
    let edit: (PagePart) -> Void
}

extension PagePart: Identifiable {}

extension EnvironmentValues {
    /// Nil where pages can't be changed.
    @Entry var editPage: EditPage? = nil
}

/// What holding a heading offers.
struct SectionMenu: View {
    let section: PageSection
    let page: EditPage
    @Environment(AppModel.self) private var app

    var body: some View {
        if let part = (try? app.core.pageParts(tracker: page.tracker.id, page: page.ref))?.first(where: { $0.id == section.id }) {
            Button(T.pageEditor.editSection, systemImage: "pencil") { page.edit(part) }
        }
        Button(T.pageEditor.removeFromPage, systemImage: "minus.circle") {
            app.core.attempt { core in
                let shown = try core.pageParts(tracker: page.tracker.id, page: page.ref).filter { $0.isShown && $0.id != section.id }.map(\.id)
                try core.setPageParts(tracker: page.tracker.id, page: page.ref, shown: shown)
            }
            app.pageChanged()
        }
        Button(T.pageEditor.editPage, systemImage: "slider.horizontal.3", action: page.open)
    }
}
