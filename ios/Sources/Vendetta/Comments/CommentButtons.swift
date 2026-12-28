import SwiftUI
import VendettaCore

/// Whose comments they are. Stands beside everything that leads to them.
// parity: comments.icon
struct ProviderIcon: View {
    let provider: CommentsProvider?
    let size: CGFloat

    var body: some View {
        if let path = provider?.iconPath { TrackerIcon(path: path, size: size) } else { Image(systemName: "bubble").font(.system(size: size * 0.8)).frame(width: size, height: size) }
    }
}

/// A chapter's comments that are open.
struct CommentsPresentation: Identifiable {
    let id = UUID()
    let page: PageRef

    init(_ provider: CommentsProvider, _ chapter: Chapter, of series: String) {
        page = chapterCommentsPage(provider: provider.id, series: series, chapter: chapter)
    }
}

/// In a menu: the comments of the only site there is, or all of them to choose from.
struct CommentMenu: View {
    let title: String
    let open: (CommentsProvider) -> Void
    @Environment(AppModel.self) private var app

    var body: some View {
        let sites = app.chapterComments
        if let only = sites.first, sites.count == 1 {
            Button { open(only) } label: { Label { Text(title) } icon: { MenuIcon(path: only.iconPath, symbol: "bubble") } }
        } else if !sites.isEmpty {
            Menu(title, systemImage: "bubble") { CommentChoices(open: open) }
        }
    }
}
struct CommentChoices: View {
    let open: (CommentsProvider) -> Void
    @Environment(AppModel.self) private var app

    var body: some View {
        ForEach(app.chapterComments, id: \.id) { site in
            Button { open(site) } label: { Label { Text(site.name) } icon: { MenuIcon(path: site.iconPath, symbol: "bubble") } }
        }
    }
}
