import SwiftUI
import VendettaCore

// parity: chapters.bookmarks
struct ChapterRow: View {
    let chapter: Chapter
    let row: ListedChapter
    let download: DownloadState?
    /// Nil outside of selecting.
    let isSelected: Bool?
    let open: () -> Void
    @Environment(\.palette) private var palette

    var body: some View {
        Button(action: open) {
            HStack(spacing: 12) {
                if let isSelected {
                    Image(systemName: isSelected ? "checkmark.circle.fill" : "circle").font(.title3).foregroundStyle(isSelected ? palette.primary : palette.muted)
                }
                VStack(alignment: .leading, spacing: 3) {
                    HStack(spacing: 6) {
                        Text(chapter.name).fontWeight(.semibold).foregroundStyle(row.isRead ? palette.muted : palette.text)
                        if let title = row.subtitle { Text(title).foregroundStyle(palette.muted) }
                    }
                    .font(.subheadline)
                    .lineLimit(1)
                    Text(details).font(.caption).foregroundStyle(palette.muted).lineLimit(1)
                }
                Spacer(minLength: 0)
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
        [row.page, chapter.releasedAt.flatMap(Dates.age), row.groups].compactMap(\.self).joined(separator: " · ")
    }
}

/// What else is from those who made a chapter.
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
    let series: String
    /// Set while the series has no source to read with.
    let link: (() -> Void)?
    let openGroup: (PageRef) -> Void
    @State private var commented: OpenedComments?
    @Environment(AppModel.self) private var app
    @Environment(\.palette) private var palette
    @Environment(\.seriesItem) private var item
    @Environment(\.openURL) private var openURL
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            ThemedList {
                if let link {
                    SwiftUI.Section {
                        Button(T.chapters.linkASource, systemImage: "link", action: link)
                    } footer: {
                        Text(T.chapters.thenChaptersOpenHere)
                    }
                }
                if let library = app.library, let tracker = app.tracker, let number = chapter.number {
                    let entry = library.entry(series)
                    if entry != nil || tracker.account != nil, let item = entry?.item ?? item {
                        SwiftUI.Section {
                            if let entry, entry.tracking.chapter == number, chapter.volume == nil || (entry.tracking.volume ?? "1") == chapter.volume {
                                Label(T.chapters.lastChapterYouRead, systemImage: "checkmark").foregroundStyle(palette.muted)
                            } else {
                                Button(T.chapters.markAsReadUpTo, systemImage: "checkmark") {
                                    library.readUpTo(chapter, of: item)
                                    app.historyChanged()
                                    dismiss()
                                }
                            }
                        } footer: {
                            if let entry, chapter.isRead(tracking: entry.tracking), let read = entry.tracking.chapter, read != number {
                                Text(T.chapters.goesBack(from: read, to: number))
                            } else if entry == nil {
                                Text(T.chapters.thisAlsoAddsTheSeries)
                            }
                        }
                    }
                }
                if !app.chapterComments.isEmpty {
                    SwiftUI.Section(T.chapters.comments) {
                        ForEach(app.chapterComments, id: \.id) { site in
                            Button { commented = OpenedComments(site, chapter, of: series) } label: {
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
        .solidSheet()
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
