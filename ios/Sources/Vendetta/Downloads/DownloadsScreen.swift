import SwiftUI
import VendettaCore

struct DownloadsScreen: View {
    var row: String?
    @Environment(AppModel.self) private var app
    @Environment(AppSettings.self) private var settings

    var body: some View {
        SettingsForm(kind: .page(.downloads), row: row) { DownloadRows() }
            .navigationTitle(T.downloads.downloads)
            .navigationBarTitleDisplayMode(.inline)
            // The settings above may allow what was waiting.
            .onChange(of: settings.downloadsOnMobile) { app.downloads.run() }
    }
}

/// The same without settings, as a tab.
struct DownloadsTab: View {
    let tracker: Tracker
    @Environment(\.palette) private var palette
    @Environment(AppModel.self) private var app

    var body: some View {
        List { DownloadRows(isOnPage: true) }
            .pageList()
            .themedBackground(palette)
            .overlay {
                if app.downloads.all.isEmpty { ContentUnavailableView(T.downloads.noDownloads, systemImage: "arrow.down.circle", description: Text(T.downloads.holdAChapterInA)) }
            }
            .tabTitle(T.downloads.downloads, tracker: tracker)
    }
}

/// What waits, then what is here.
private struct DownloadRows: View {
    /// Between a tracker's pages, and not in the settings.
    var isOnPage = false
    @State private var asks = false
    @State private var cancels = false
    @Environment(\.palette) private var palette
    @Environment(AppModel.self) private var app

    private struct Series: Identifiable {
        let id: String
        let tracker: String
        let item: SeriesItem
        let chapters: [Download]
        var size: UInt64 { chapters.reduce(0) { $0 + $1.size } }
    }

    var body: some View {
        let downloads = app.downloads
        let isPaused = downloads.isPaused
        let all = downloads.all
        let open = all.filter { $0.state != .done }
        let done = Dictionary(grouping: all.filter { $0.state == .done }) { "\($0.tracker) \($0.item.id)" }
            .map { Series(id: $0.key, tracker: $0.value[0].tracker, item: $0.value[0].item, chapters: $0.value) }
            .sorted { $0.item.title.localizedCompare($1.item.title) == .orderedAscending }
        let canRetry = open.contains { if case .failed = $0.state { true } else { false } }
        Group {
            if isOnPage {
                if !open.isEmpty {
                    ListHeading(title: isPaused ? T.downloads.paused : T.downloads.waiting, count: open.count).pagePart(top: 12, bottom: 10)
                    HStack(spacing: 10) {
                        button(isPaused ? T.downloads.resume : T.downloads.pause, isPaused ? "play" : "pause") { downloads.setPaused(!isPaused) }
                        if canRetry { button(T.common.tryAgain, "arrow.clockwise") { downloads.retry() } }
                        cancelling(button(T.downloads.cancelAll, "xmark") { cancels = true })
                    }
                    .padding(.horizontal, Sizes.margin).pagePart(bottom: 6)
                    if !isPaused, let pause = downloads.pause { Text(pause).font(.footnote).foregroundStyle(palette.muted).padding(.horizontal, Sizes.margin).pagePart(top: 4, bottom: 4) }
                    ForEach(Array(open.enumerated()), id: \.element) { index, download in row(download, open).pageRow(index, palette) }
                }
                if !done.isEmpty {
                    ListHeading(title: T.downloads.onThisDevice, count: done.count).pagePart(top: open.isEmpty ? 12 : 28, bottom: 2)
                    ForEach(Array(done.enumerated()), id: \.element.id) { index, series in row(series).pageRow(index, palette) }
                    deleting(button(T.downloads.deleteAllDownloads, "trash") { asks = true }).padding(.horizontal, Sizes.margin).pagePart(top: 20, bottom: 20)
                }
            } else {
                if !open.isEmpty {
                    SwiftUI.Section {
                        Button(isPaused ? T.downloads.resume : T.downloads.pause) { downloads.setPaused(!isPaused) }
                        if canRetry { Button(T.common.tryAgain) { downloads.retry() } }
                        cancelling(Button(T.downloads.cancelAll, role: .destructive) { cancels = true })
                        ForEach(open, id: \.self) { row($0, open) }
                    } header: { Text(isPaused ? T.downloads.paused : T.downloads.waiting) } footer: { if !isPaused, let pause = downloads.pause { Text(pause) } }
                }
                if !done.isEmpty {
                    SwiftUI.Section(T.downloads.onThisDevice) { ForEach(done) { row($0) } }
                    SwiftUI.Section { deleting(Button(T.downloads.deleteAllDownloads, role: .destructive) { asks = true }) }
                }
            }
        }
    }

    /// They belong to a button each, because what is around them is many rows.
    private func cancelling(_ button: some View) -> some View {
        button.confirmationDialog(T.downloads.cancelAllDownloads, isPresented: $cancels, titleVisibility: .visible) {
            Button(T.downloads.cancelDownloads, role: .destructive) { app.downloads.cancelAll() }
        } message: { Text(T.downloads.whatIsAlreadyHereStays) }
    }
    private func deleting(_ button: some View) -> some View {
        button.confirmationDialog(T.downloads.deleteAllDownloads2, isPresented: $asks, titleVisibility: .visible) {
            Button(T.downloads.deleteAll, role: .destructive) { app.downloads.remove() }
        }
    }

    /// Like the buttons of pages.
    private func button(_ title: String, _ icon: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Label(title, systemImage: icon).font(.subheadline.weight(.semibold)).lineLimit(1).minimumScaleFactor(0.8).foregroundStyle(palette.text)
                .padding(.horizontal, 10).frame(maxWidth: .infinity, minHeight: 44).pill(prominent: false, palette: palette).contentShape(palette.control)
        }
        .buttonStyle(.plain)
    }

    private func row(_ download: Download, _ open: [Download]) -> some View {
        line(download).contextMenu {
            if download.state == .waiting, download != open.first(where: { $0.state == .waiting }) {
                Button(T.downloads.downloadNext, systemImage: "arrow.up.to.line") { withAnimation { app.downloads.first(download) } }
            }
            Button(T.downloads.openSeries, systemImage: "book") { app.show(download.item.id, of: download.tracker) }
            Button(T.common.remove, systemImage: "trash", role: .destructive) { remove(download) }
        }
    }

    private func row(_ series: Series) -> some View {
        Button { app.show(series.item.id, of: series.tracker) } label: {
            HStack(spacing: Sizes.gap) {
                Cover(url: series.item.cover, width: Sizes.cover, isMature: series.item.mature)
                VStack(alignment: .leading, spacing: Sizes.lines) {
                    Text(series.item.title).font(.subheadline.weight(.semibold)).lineLimit(2)
                    Text("\(T.counts.chapters(series.chapters.count)) · \(Int64(series.size).formatted(.byteCount(style: .file).locale(Texts.locale)))").font(.footnote).foregroundStyle(muted)
                }
                Spacer(minLength: 0)
            }
            .contentShape(.rect)
        }
        .foregroundStyle(isOnPage ? palette.text : .primary)
        .swipeActions { Button(T.common.delete, role: .destructive) { remove(series) }.tint(.red) }
        .contextMenu {
            // Others know it by another id, and the settings lie over what the menu opens.
            if isOnPage, series.tracker == app.tracker?.id {
                SeriesMenu(item: series.item)
                Divider()
            }
            Button(T.downloads.removeDownloads, systemImage: "arrow.down.circle.dotted", role: .destructive) { remove(series) }
        }
    }
    private var muted: Color { isOnPage ? palette.muted : .secondary }

    private func remove(_ download: Download) {
        app.downloads.remove(tracker: download.tracker, series: download.item.id, chapters: [download.chapter])
    }
    private func remove(_ series: Series) {
        app.downloads.remove(tracker: series.tracker, series: series.item.id, chapters: series.chapters.map(\.chapter))
    }

    private func line(_ download: Download) -> some View {
        VStack(alignment: .leading, spacing: Sizes.lines) {
            Text(download.item.title).font(.subheadline.weight(.semibold)).lineLimit(1)
            HStack {
                Text(download.name)
                Spacer()
                if case .loading = download.state { Text(T.counts.of(number: download.done, total: download.pages)).monospacedDigit() }
            }
            .font(.footnote).foregroundStyle(muted)
            if case .failed(let reason) = download.state { Text(reason).font(.footnote).foregroundStyle(.red) }
        }
        .swipeActions { Button(T.common.remove, role: .destructive) { remove(download) }.tint(.red) }
    }
}
