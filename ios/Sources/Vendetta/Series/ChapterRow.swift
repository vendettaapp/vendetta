import SwiftUI
import VendettaCore

// parity: chapters.bookmarks
struct ChapterRow: View {
    let chapter: Chapter
    let row: ChapterListItem
    let download: DownloadState?
    /// Nil outside of selecting.
    let isSelected: Bool?
    let open: () -> Void
    @Environment(\.palette) private var palette

    var body: some View {
        Button(action: open) {
            HStack(spacing: 12) {
                if let isSelected { SelectionCircle(isSelected: isSelected) }
                VStack(alignment: .leading, spacing: 3) {
                    LabelValueLayout {
                        Text(chapter.name).fontWeight(.semibold).foregroundStyle(row.isRead ? palette.muted : palette.text)
                        if let title = row.subtitle { Text(title).foregroundStyle(palette.muted) }
                    }
                    .font(.subheadline)
                    .lines(1)
                    Text(details).font(.caption).foregroundStyle(palette.muted).lines(1)
                }
                Spacer(minLength: 0)
                // parity: chapters.locked
                if row.isLocked { Image(systemName: "lock.fill").font(.caption).foregroundStyle(palette.muted).accessibilityLabel(T.chapters.isLocked) }
                if let download { DownloadMark(state: download) }
                if row.isBookmarked { Image(systemName: "bookmark.fill").font(.caption).foregroundStyle(palette.link).accessibilityLabel(T.chapters.bookmarked) }
                if row.isNext {
                    Text(T.chapters.next).font(.caption2.bold()).foregroundStyle(palette.onPrimary)
                        .padding(.horizontal, 8).padding(.vertical, 3).background(palette.primary, in: .capsule)
                } else if row.isRead {
                    Image(systemName: "checkmark").font(.caption.bold()).foregroundStyle(palette.muted).accessibilityLabel(T.chapters.isRead)
                }
            }
            .padding(.horizontal, Sizes.margin)
            .frame(minHeight: 56)
        }
        .buttonStyle(PressStyle())
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(isSelected == true ? [.isButton, .isSelected] : .isButton)
    }

    private var details: String {
        [row.progressText, chapter.releasedAt.flatMap(Dates.age), row.groups].compactMap(\.self).joined(separator: " · ")
    }
}

/// What can be done with a chapter, by holding it.
struct ChapterMenu: View {
    let model: ChapterListModel
    let chapter: Chapter
    let row: ChapterListItem
    let listed: ChapterListModel.LoadedList
    @Environment(\.perform) private var perform

    var body: some View {
        if let selection = model.selection {
            if selection.state.anchor != row.id { Button(T.chapters.selectUpToHere, systemImage: "checkmark.circle") { selection.selectRange(to: row.id) } }
        } else {
            actions
        }
    }
    @ViewBuilder private var actions: some View {
        let actions = chapterActions(rows: [row])
        if !model.links.isEmpty {
            Button(T.chapters.readIt, systemImage: "book.pages") { model.open(chapter) }
            // parity: chapters.from-first-page
            if row.progressText != nil { Button(T.chapters.readFromFirstPage, systemImage: "arrow.counterclockwise") { model.open(chapter, fromFirstPage: true) } }
            // parity: chapters.private
            if !AppSettings.shared.isPrivate { Button(T.chapters.readPrivately, systemImage: "eye.slash") { model.open(chapter, isPrivate: true) } }
        }
        Button(T.chapters.details, systemImage: "info.circle") { model.openedChapter = chapter }
        // parity: chapters.comments
        CommentMenu(title: T.chapters.comments) { model.showComments($0, chapter) }
        GroupMenu(chapter: chapter) { perform.open(.page($0)) }
        Button(row.isBookmarked ? T.chapters.removeBookmark : T.chapters.bookmark, systemImage: row.isBookmarked ? "bookmark.slash" : "bookmark") { model.bookmark([chapter], !row.isBookmarked) }
        // parity: chapters.correct-number
        Menu(T.chapters.wrongNumber, systemImage: "number") {
            Button(T.chapters.correctNumber) { (model.typedNumber, model.renumberedChapter) = (chapter.number ?? "", chapter) }
            if chapter.number != nil { Button(T.chapters.doesntCount) { model.setNumber(nil, of: chapter) } }
            if let original = chapter.originalNumber { Button(T.chapters.useNumber(number: original)) { model.setNumber(original, of: chapter) } }
        }
        if actions.canMarkRead { Button(T.chapters.markAsRead, systemImage: "checkmark") { model.markRead([chapter]) } }
        if row.olderUnreadCount > 0 { Button(T.chapters.markOlderAsRead, systemImage: "checkmark.rectangle.stack") { model.markRead(listed.olderUnread(than: row)) } }
        if actions.canMarkUnread { Button(T.chapters.markAsUnread, systemImage: "arrow.uturn.backward") { model.markUnread([chapter]) } }
        if model.downloads[row.id] != nil {
            RemoveButton(T.chapters.removeDownload) { model.removeDownload(chapter) }
        } else if !model.links.isEmpty {
            Button(T.chapters.downloadIt, systemImage: "arrow.down.circle") { model.download([chapter]) }
        }
        Button(T.chapters.select, systemImage: "checkmark.circle") { withAnimation(.snappy) { model.selection = ChapterSelection(rows: listed.content.items, ids: [row.id]) } }
    }
}

/// Stands above the first chapter of a volume, with what can be done with all of its chapters.
// parity: chapters.volumes
struct VolumeRow: View {
    let model: ChapterListModel
    let volume: VolumeHeading
    let listed: ChapterListModel.LoadedList
    @Environment(\.palette) private var palette

    var body: some View {
        if let selection = model.selection {
            let isSelected = selection.ids.isSuperset(of: volume.chapterIds)
            Button { selection.toggle(volume) } label: { label(isSelected) }
                .buttonStyle(.plain)
                .accessibilityAddTraits(isSelected ? .isSelected : [])
        } else {
            Menu { actions } label: { label(nil) }.buttonStyle(.plain)
        }
    }

    @ViewBuilder private var actions: some View {
        let ids = Set(volume.chapterIds)
        let actions = chapterActions(rows: listed.content.items.filter { ids.contains($0.id) })
        let chapters = volume.chapterIds.compactMap { listed.chaptersById[$0] }
        if actions.canMarkRead { Button(T.chapters.markAsRead, systemImage: "checkmark") { model.markRead(chapters) } }
        if actions.canMarkUnread { Button(T.chapters.markAsUnread, systemImage: "arrow.uturn.backward") { model.markUnread(chapters) } }
        if !model.links.isEmpty { Button(T.chapters.downloadIt, systemImage: "arrow.down.circle") { model.download(chapters) } }
        Button(T.chapters.select, systemImage: "checkmark.circle") { withAnimation(.snappy) { model.selection = ChapterSelection(rows: listed.content.items, ids: volume.chapterIds) } }
    }

    private func label(_ isSelected: Bool?) -> some View {
        HStack(spacing: isSelected == nil ? 8 : 12) {
            if let isSelected { SelectionCircle(isSelected: isSelected) }
            Text(volume.title).font(.subheadline.weight(.semibold)).foregroundStyle(palette.text)
            Text(volume.range).font(.caption).foregroundStyle(palette.muted)
            Spacer(minLength: 0)
            if isSelected == nil { Image(systemName: "ellipsis").foregroundStyle(palette.muted) }
        }
        .lineLimit(1)
        .padding(.horizontal, Sizes.margin)
        .frame(minHeight: 44)
        .background(palette.fill.opacity(0.35))
        .contentShape(.rect)
    }
}

private struct SelectionCircle: View {
    let isSelected: Bool
    @Environment(\.palette) private var palette

    var body: some View { Image(systemName: isSelected ? "checkmark.circle.fill" : "circle").font(.title3).foregroundStyle(isSelected ? palette.mark : palette.muted) }
}

/// What else is by the group that made a chapter.
// parity: chapters.group-page
struct GroupMenu: View {
    let chapter: Chapter
    let open: (PageRef) -> Void

    var body: some View {
        let groups = chapter.groupsWithPage()
        if let only = groups.first, groups.count == 1 {
            Button(T.chapters.moreFrom(group: only.name), systemImage: "person.2") { only.page.map(open) }
        } else if !groups.isEmpty {
            Menu(T.chapters.moreFromGroups, systemImage: "person.2") {
                ForEach(groups, id: \.name) { group in Button(group.name) { group.page.map(open) } }
            }
        }
    }
}

/// Everything known about one chapter, and what can be done with it.
struct ChapterSheet: View {
    let chapter: Chapter
    let model: ChapterListModel
    let openGroup: (PageRef) -> Void
    @State private var commented: CommentsPresentation?
    @Environment(AppModel.self) private var app
    @Environment(\.palette) private var palette
    @Environment(\.openURL) private var openURL
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            ThemedList {
                if model.links.isEmpty {
                    SwiftUI.Section {
                        if model.isFindingSource {
                            Label { Text(T.finding.looking) } icon: { ProgressView() }.foregroundStyle(palette.muted)
                        } else {
                            Button(T.chapters.linkASource, systemImage: "link") {
                                model.openedChapter = nil
                                model.sources.isLinking = true
                            }
                        }
                    } footer: {
                        Text(T.chapters.thenChaptersOpenHere).muted()
                    }
                }
                if let library = app.library, let tracker = app.tracker {
                    let entry = library.entry(model.item.id)
                    if entry != nil || tracker.account != nil, let option = chapter.readUpToOption(tracking: entry?.tracking) {
                        SwiftUI.Section {
                            switch option {
                            case .isLastRead: Label(T.chapters.lastChapterYouRead, systemImage: "checkmark").foregroundStyle(palette.muted)
                            case .markRead:
                                Button(T.chapters.markAsReadUpTo, systemImage: "checkmark") {
                                    library.readUpTo(chapter, of: entry?.item ?? model.item)
                                    dismiss()
                                }
                            }
                        } footer: {
                            if entry == nil {
                                Text(T.chapters.thisAlsoAddsTheSeries).muted()
                            } else if case .markRead(let read?) = option, let number = chapter.number {
                                Text(T.chapters.goesBack(from: read, to: number)).muted()
                            }
                        }
                    }
                }
                if !app.chapterComments.isEmpty {
                    SwiftUI.Section(T.chapters.comments) {
                        ForEach(app.chapterComments, id: \.id) { site in
                            Button { commented = CommentsPresentation(site, chapter, of: model.item.id) } label: {
                                HStack(spacing: 10) {
                                    ProviderIcon(provider: site, size: 24)
                                    Text(site.name).foregroundStyle(palette.text)
                                }
                            }
                        }
                    }
                }
                SwiftUI.Section(T.chapters.releases) {
                    ForEach(chapter.uploads, id: \.id) { upload in
                        Button { if let url = upload.url.flatMap(URL.init(string:)) { openURL(url) } } label: { row(upload) }
                            .disabled(upload.url == nil)
                    }
                }
                let groups = chapter.groupsWithPage()
                if !groups.isEmpty {
                    SwiftUI.Section(T.chapterOptions.groups) {
                        ForEach(groups, id: \.name) { group in
                            Button { group.page.map(openGroup) } label: {
                                LabeledContent { Image(systemName: "chevron.right").font(.footnote.bold()).foregroundStyle(palette.muted) } label: { Text(group.name).foregroundStyle(palette.text) }
                                    .contentShape(.rect)
                            }
                        }
                    }
                }
            }
            .navigationTitle(chapter.name)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button(T.common.done) { dismiss() } } }
        }
        .tint(palette.link)
        .modifier(UndoBar(bottom: 8))
        .opaqueSheet()
        .sheet(item: $commented) { CommentsSheet(page: $0.page) }
    }

    private func row(_ upload: Upload) -> some View {
        HStack(spacing: 10) {
            VStack(alignment: .leading, spacing: 3) {
                HStack(spacing: 6) {
                    Text(upload.groups.isEmpty ? T.chapters.unknownGroup : upload.groups.map(\.name).joined(separator: ", ")).foregroundStyle(palette.text)
                    if upload.official { Image(systemName: "checkmark.seal.fill").foregroundStyle(palette.link).accessibilityLabel(T.chapters.official) }
                }
                .font(.subheadline)
                HStack(spacing: 8) {
                    if let age = upload.releasedAt.flatMap(Dates.age) { Text(age) }
                    StatLine(stats: upload.stats)
                }
                .font(.caption).foregroundStyle(palette.muted)
            }
            Spacer(minLength: 0)
            if upload.url != nil { Image(systemName: "arrow.up.right").font(.caption.bold()).foregroundStyle(palette.muted) }
        }
        .contentShape(.rect)
    }
}
