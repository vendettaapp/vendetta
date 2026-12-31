import SwiftUI
import VendettaCore

/// Threads, each with the answers under it.
// parity: page.comments
struct CommentList: View {
    let items: [Comment]
    var provider: String?
    var heading: String?
    var notice: String?
    var buttons: [ActionButton] = []
    @State private var activeSheet: AppSheet?
    @Environment(AppModel.self) private var app
    @Environment(\.palette) private var palette
    @Environment(\.perform) private var perform

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            if let heading {
                HStack(spacing: 8) {
                    ProviderIcon(provider: site, size: 20)
                    Text(heading).font(.subheadline.weight(.semibold)).foregroundStyle(palette.text)
                }
                .padding(.horizontal, Sizes.margin)
                .accessibilityElement(children: .combine)
            }
            if let notice {
                VStack(spacing: 10) {
                    ProviderIcon(provider: site, size: 36)
                    Text(notice).font(.subheadline).foregroundStyle(palette.muted).multilineTextAlignment(.center)
                }
                .frame(maxWidth: .infinity).padding(.horizontal, Sizes.margin).padding(.vertical, 12)
            }
            if !buttons.isEmpty { ActionRow(buttons: buttons).environment(\.perform, commentActionHandler) }
            threads
        }
        .reportsOpenSheet(while: activeSheet != nil)
        .sheet(item: $activeSheet) { StartSheet(sheet: $0) }
    }
    private var site: CommentsProvider? { app.comments.first { $0.id == provider } }
    /// The sheet has to come from here, because this can be on one itself.
    private var commentActionHandler: ActionHandler {
        var performer = perform
        performer.openSheet = { activeSheet = $0 }
        return performer
    }

    @ViewBuilder private var threads: some View {
        let all = items.reduce(into: [[Comment]]()) { all, comment in
            if comment.depth == 0 || all.isEmpty { all.append([comment]) } else { all[all.count - 1].append(comment) }
        }
        LazyVStack(alignment: .leading, spacing: 0) {
            ForEach(all.withStableKeys { $0[0].name }) { thread in
                if thread.index > 0 { Divider().overlay(palette.border).padding(.horizontal, Sizes.margin) }
                Thread(comments: thread.value).padding(.vertical, 14)
            }
        }
        .padding(.top, items.isEmpty ? 0 : -14)
    }

    private struct Thread: View {
        let comments: [Comment]
        @State private var isOpen = false
        @Environment(\.palette) private var palette
        private static let replies = 2

        var body: some View {
            // One more is not worth a button.
            let shown = isOpen || comments.count <= Self.replies + 2 ? comments : Array(comments.prefix(Self.replies + 1))
            VStack(alignment: .leading, spacing: 14) {
                ForEach(shown.withStableKeys(\.name)) { row in
                    let comment = row.value
                    // Further in there would be no room left for the text.
                    CommentView(comment: comment).padding(.leading, CGFloat(min(comment.depth, 3)) * 22)
                        .background(alignment: .leading) {
                            if palette.style.connectsReplies, comment.depth > 0 { palette.border.frame(width: 1).padding(.leading, Sizes.margin + CGFloat(min(comment.depth, 3) - 1) * 22 + 14).padding(.vertical, -14) }
                        }
                }
                if shown.count < comments.count {
                    Button(T.comments.moreAnswers(comments.count - shown.count)) { withAnimation(.snappy) { isOpen = true } }
                        .font(.footnote.weight(.semibold)).foregroundStyle(palette.link).buttonStyle(.plain).padding(.leading, Sizes.margin + 22)
                }
            }
        }
    }
}

/// Opinions of a sentence, with how many agree.
// parity: comments.votes
struct VoteList: View {
    let items: [Comment]
    @Environment(\.palette) private var palette

    var body: some View {
        LazyVStack(spacing: 0) {
            ForEach(items.withStableKeys(\.name)) { row in
                let item = row.value
                if row.index > 0 { Divider().overlay(palette.border) }
                HStack(alignment: .top, spacing: 0) {
                    VStack(spacing: 2) {
                        Image(systemName: "arrowtriangle.up.fill").font(.caption2)
                        Text(Texts.short(item.likes ?? 0)).font(.footnote.weight(.semibold).monospacedDigit())
                    }
                    .foregroundStyle(palette.muted).frame(width: 52)
                    .accessibilityElement(children: .ignore).accessibilityLabel(T.comments.likes(item.likes ?? 0))
                    VStack(alignment: .leading, spacing: 3) {
                        Text(item.author).font(.caption).foregroundStyle(palette.muted).lineLimit(1)
                        ExpandableText(text: item.text, limit: 12).padding(.horizontal, -Sizes.margin)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
                .padding(.vertical, 12).padding(.trailing, 14)
                .contextMenu { Button(T.comments.copyText, systemImage: "doc.on.doc") { UIPasteboard.general.string = item.text } }
            }
        }
        .panel(palette)
        .padding(.horizontal, Sizes.margin)
    }
}

private struct CommentView: View {
    let comment: Comment
    @State private var viewedImage: ImageViewerItem?
    @Environment(AppModel.self) private var app
    @Environment(\.palette) private var palette

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 8) {
                RemoteImage(comment.avatar, size: 28, icon: "person.fill").frame(width: 28, height: 28).clipShape(.circle)
                Text(comment.author).font(.footnote.weight(.semibold)).foregroundStyle(palette.text).lineLimit(1)
                let facts = [comment.createdAt.flatMap(Dates.age), comment.status].compactMap(\.self)
                if !facts.isEmpty { Text(facts.joined(separator: " · ")).font(.caption).foregroundStyle(palette.muted).lineLimit(1) }
                Spacer(minLength: 0)
                if let likes = comment.likes, likes != 0 {
                    Label(Texts.short(likes), systemImage: likes > 0 ? "hand.thumbsup" : "hand.thumbsdown")
                        .labelStyle(.titleAndIcon).font(.caption.monospacedDigit()).foregroundStyle(palette.muted)
                        .accessibilityLabel(likes > 0 ? T.comments.likes(likes) : Texts.short(likes))
                }
                if let score = comment.score {
                    HStack(spacing: 3) {
                        Image(systemName: "star.fill").foregroundStyle(palette.star)
                        Text(score).foregroundStyle(palette.text)
                    }
                    .font(.footnote.weight(.semibold))
                }
            }
            .padding(.horizontal, Sizes.margin)
            if let title = comment.title { Text(title).font(.subheadline.bold()).foregroundStyle(palette.text).padding(.horizontal, Sizes.margin) }
            if !comment.text.isEmpty { ExpandableText(text: comment.text, limit: 10) }
            VoteCounts(up: comment.upvotes, down: comment.downvotes, replies: comment.replies).padding(.horizontal, Sizes.margin)
            if let first = comment.images.first {
                if comment.images.count == 1 {
                    // As large as it fits, but never a screen of its own.
                    picture(first).frame(maxWidth: 260 * aspect(first)).frame(maxWidth: .infinity, alignment: .leading).padding(.horizontal, Sizes.margin)
                } else {
                    Sideways { HStack(spacing: 8) { ForEach(comment.images, id: \.url) { picture($0).frame(width: 220 * aspect($0), height: 220) } } }
                }
            }
        }
        .reportsOpenSheet(while: viewedImage != nil)
        .fullScreenCover(item: $viewedImage) { ImageViewer(images: comment.images.map(\.url), selected: $0.id) }
        .contextMenu {
            if !comment.text.isEmpty { Button(T.comments.copyText, systemImage: "doc.on.doc") { UIPasteboard.general.string = comment.text } }
            // parity: comments.hide
            RemoveButton(T.comments.hidePerson(name: comment.author), symbol: "eye.slash") { Task { try? await app.updateCommentSettings { try $0.setCommentAuthorHidden(person: comment.author, hidden: true) } } }
        }
    }

    private func aspect(_ image: CommentImage) -> Double { min(max(image.aspect ?? 1, 0.4), 3) }
    private func picture(_ image: CommentImage) -> some View {
        Button { viewedImage = ImageViewerItem(id: image.url) } label: {
            RemoteImage(image.url, size: 480).aspectRatio(aspect(image), contentMode: .fit).clipShape(.rect(cornerRadius: palette.cornerRadius, style: .continuous))
        }
        .buttonStyle(.plain)
        .accessibilityLabel(T.comments.picture)
    }
}
