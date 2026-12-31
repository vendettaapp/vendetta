import SwiftUI
import VendettaCore

struct CommentsView: View {
    let set: CommentSet
    let section: String

    var body: some View {
        switch set.layout {
        case .thread: CommentList(items: set.items, provider: set.provider, heading: set.heading, notice: set.note, buttons: set.buttons)
        case .votes: VoteList(items: set.items)
        case .reviews, .cards: ReviewList(reviews: set.items, isRail: set.layout == .cards, section: section)
        }
    }
}

/// Over the reader, which stays where it was.
struct CommentsSheet: View {
    let page: PageRef
    @Environment(AppModel.self) private var app
    @Environment(\.dismiss) private var dismiss
    @Environment(\.colorScheme) private var scheme

    var body: some View {
        if let tracker = app.tracker {
            Stack(tracker: tracker) {
                PageScreen(tracker: tracker, ref: page)
                    .toolbar { ToolbarItem(placement: .confirmationAction) { Button(T.common.done) { dismiss() } } }
            }
            .modifier(UndoBar(bottom: 8))
            .opaqueSheet()
        }
    }
}
