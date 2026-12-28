import SwiftUI
import VendettaCore

/// The page that a section stands on, for changing it from there.
struct PageEditing {
    let tracker: Tracker
    let ref: PageRef
    let open: () -> Void
    let edit: (EditableSection) -> Void
}

extension EditableSection: Identifiable {}

extension EnvironmentValues {
    /// Nil where pages can't be changed.
    @Entry var pageEditing: PageEditing? = nil
}

/// What holding a heading offers.
struct SectionMenu: View {
    let section: PageSection
    let page: PageEditing
    @Environment(AppModel.self) private var app

    var body: some View {
        if let part = app.core.logErrors({ try $0.editableSections(tracker: page.tracker.id, page: page.ref) })?.first(where: { $0.id == section.id }) {
            Button(T.pageEditor.editSection, systemImage: "pencil") { page.edit(part) }
        }
        Button(T.pageEditor.removeFromPage, systemImage: "minus.circle") {
            app.core.showErrors { core in
                let shown = try core.editableSections(tracker: page.tracker.id, page: page.ref).filter { $0.isVisible && $0.id != section.id }.map(\.id)
                try core.setVisibleSections(tracker: page.tracker.id, page: page.ref, shown: shown)
            }
            app.pageChanged()
        }
        Button(T.pageEditor.editPage, systemImage: "slider.horizontal.3", action: page.open)
    }
}
