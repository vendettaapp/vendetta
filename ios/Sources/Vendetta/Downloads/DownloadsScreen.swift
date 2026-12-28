import SwiftUI
import VendettaCore

struct DownloadsScreen: View {
    var row: String?
    @Environment(AppModel.self) private var app
    @Environment(AppSettings.self) private var settings

    var body: some View {
        SettingsForm(kind: .page(.downloads), row: row) { DownloadRows() }
            .task(id: [app.downloads.revision, app.historyRevision, settings.revision]) { await app.downloads.loadFinishedDownloads() }
            .navigationTitle(T.downloads.downloads)
            .navigationBarTitleDisplayMode(.inline)
            // The settings above may allow what was waiting.
            .onChange(of: settings.revision) { app.downloads.run("a setting changed") }
    }
}

/// The same without settings, as a tab.
struct DownloadsTab: View {
    let tracker: Tracker
    @Environment(\.palette) private var palette
    @Environment(AppModel.self) private var app
    @Environment(AppSettings.self) private var settings

    var body: some View {
        List { DownloadRows(isOnPage: true) }
            .task(id: [app.downloads.revision, app.historyRevision, settings.revision]) { await app.downloads.loadFinishedDownloads() }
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
    @State private var confirmsDelete = false
    @State private var confirmsCancel = false
    @State private var confirmsDeleteFinished = false
    /// The series whose chapters go to the folder that is picked.
    @State private var seriesToExport: DownloadedSeries?
    @State private var pickerKind: PickerKind?
    /// Where something can be done about a source that doesn't work.
    @State private var sheet: AppSheet?
    @Environment(\.palette) private var palette
    @Environment(AppModel.self) private var app

    private struct DownloadedSeries: Identifiable {
        let id: String
        let tracker: String
        let item: SeriesItem
        let chapters: [Download]
        var size: UInt64 { chapters.reduce(0) { $0 + $1.size } }
    }

    /// In the settings it's about space, on a page about what to read.
    private func isOrderedBefore(_ a: DownloadedSeries, _ b: DownloadedSeries) -> Bool {
        if !isOnPage, a.size != b.size { return a.size > b.size }
        return a.item.title.localizedCompare(b.item.title) == .orderedAscending
    }

    var body: some View {
        let downloads = app.downloads
        let isPaused = downloads.isPaused
        let all = downloads.all
        let open = all.filter { $0.state != .completed }
        let done = Dictionary(grouping: all.filter { $0.state == .completed }) { "\($0.tracker) \($0.item.id)" }
            .map { DownloadedSeries(id: $0.key, tracker: $0.value[0].tracker, item: $0.value[0].item, chapters: $0.value) }
            .sorted(by: isOrderedBefore)
        let read = done.isEmpty ? nil : downloads.finishedDownloads
        let canRetry = open.contains { $0.state.problem != nil }
        Group {
            if isOnPage {
                if !open.isEmpty {
                    ListHeading(title: isPaused ? T.downloads.paused : T.downloads.waiting, count: open.count).pagePart(top: 12, bottom: 10)
                    HStack(spacing: 10) {
                        button(isPaused ? T.downloads.resume : T.downloads.pause, isPaused ? "play" : "pause") { downloads.setPaused(!isPaused) }
                        if canRetry { button(T.common.tryAgain, "arrow.clockwise") { downloads.retry() } }
                        cancelling(button(T.downloads.cancelAll, "xmark") { confirmsCancel = true })
                    }
                    .padding(.horizontal, Sizes.margin).pagePart(bottom: 6)
                    if !isPaused, let pause = downloads.pauseReason { Text(pause).font(.footnote).foregroundStyle(palette.muted).padding(.horizontal, Sizes.margin).pagePart(top: 4, bottom: 4) }
                    if !isPaused, downloads.needsMobileDataPermission { button(T.downloads.useMobileDataOnce, "antenna.radiowaves.left.and.right") { downloads.useMobileData() }.padding(.horizontal, Sizes.margin).pagePart(top: 4, bottom: 6) }
                    ForEach(Array(open.enumerated()), id: \.element) { index, download in row(download, open).pageRow(index, palette) }
                }
                if !done.isEmpty {
                    ListHeading(title: T.downloads.onThisDevice, count: done.count).pagePart(top: open.isEmpty ? 12 : 28, bottom: 2)
                    ForEach(Array(done.enumerated()), id: \.element.id) { index, series in row(series).pageRow(index, palette) }
                    VStack(spacing: 10) {
                        if let read { deletingRead(button(T.downloads.deleteReadChapters, "trash") { confirmsDeleteFinished = true }, read) }
                        deleting(button(T.downloads.deleteAllDownloads, "trash") { confirmsDelete = true })
                    }
                    .padding(.horizontal, Sizes.margin).pagePart(top: 20, bottom: 20)
                }
            } else {
                if !open.isEmpty {
                    SwiftUI.Section {
                        Button(isPaused ? T.downloads.resume : T.downloads.pause) { downloads.setPaused(!isPaused) }
                        if !isPaused, downloads.needsMobileDataPermission { Button(T.downloads.useMobileDataOnce) { downloads.useMobileData() } }
                        if canRetry { Button(T.common.tryAgain) { downloads.retry() } }
                        cancelling(Button(T.downloads.cancelAll, role: .destructive) { confirmsCancel = true })
                        ForEach(open, id: \.self) { row($0, open) }
                    } header: { Text(isPaused ? T.downloads.paused : T.downloads.waiting) } footer: { if !isPaused, let pause = downloads.pauseReason { Text(pause) } }
                }
                if !done.isEmpty {
                    SwiftUI.Section { ForEach(done) { row($0) } } header: { Text(T.downloads.onThisDevice) } footer: {
                        if let free = Device.freeSpace { Text(T.downloads.space(free: size(free), used: size(done.reduce(0) { $0 + $1.size }))) }
                    }
                    SwiftUI.Section {
                        if let read { deletingRead(Button(T.downloads.deleteReadChapters, role: .destructive) { confirmsDeleteFinished = true }, read) }
                        deleting(Button(T.downloads.deleteAllDownloads, role: .destructive) { confirmsDelete = true })
                    }
                }
            }
        }
    }

    /// They belong to a button each, because what is around them is many rows.
    private func cancelling(_ button: some View) -> some View {
        button.confirmationDialog(T.downloads.cancelAllDownloads, isPresented: $confirmsCancel, titleVisibility: .visible) {
            Button(T.downloads.cancelDownloads, role: .destructive) { app.downloads.cancelAll() }
        } message: { Text(T.downloads.whatIsAlreadyHereStays) }
        .sheet(item: $sheet) { StartSheet(sheet: $0) }
    }
    private func deleting(_ button: some View) -> some View {
        button.confirmationDialog(T.downloads.deleteAllDownloads2, isPresented: $confirmsDelete, titleVisibility: .visible) {
            Button(T.downloads.deleteAll, role: .destructive) { app.downloads.remove() }
        }
        .background { FilePicker(picks: $pickerKind) { if let seriesToExport { app.downloads.save(seriesToExport.chapters, as: seriesToExport.id, to: $1[0]) } } }
    }

    private func deletingRead(_ button: some View, _ read: ReadDownloads) -> some View {
        button.confirmationDialog(T.downloads.deleteReadQuestion(read.chapterCount), isPresented: $confirmsDeleteFinished, titleVisibility: .visible) {
            Button(T.common.delete, role: .destructive) { app.downloads.removeFinished() }
        } message: { Text(T.downloads.thisFrees(size: size(read.size))) }
    }
    private func size(_ bytes: UInt64) -> String { Int64(bytes).formatted(.byteCount(style: .file).locale(Texts.locale)) }

    /// Like the buttons of pages.
    private func button(_ title: String, _ icon: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Label(title, systemImage: icon).font(.subheadline.weight(.semibold)).lineLimit(1).minimumScaleFactor(0.8).foregroundStyle(palette.text)
                .padding(.horizontal, 10).frame(maxWidth: .infinity, minHeight: 44).pill(prominent: false, palette: palette).contentShape(palette.control)
        }
        .buttonStyle(.plain)
    }

    private func row(_ download: Download, _ open: [Download]) -> some View {
        Menu {
            // parity: downloads.queue-ways
            if let step = download.state.problem?.suggestedAction { Button(step.label, systemImage: "arrow.up.forward.square") { sheet = step.target.take() } }
            if download.state.isWaiting, download != open.first(where: \.state.isWaiting) {
                Button(T.downloads.downloadNext, systemImage: "arrow.up.to.line") { withAnimation { app.downloads.prioritize(download) } }
            }
            Button(T.downloads.openSeries, systemImage: "book") { app.show(download.item.id, of: download.tracker) }
            RemoveButton(T.common.remove) { remove(download) }
        } label: { line(download).contentShape(.rect) }
            .buttonStyle(.plain)
            .swipeActions { Button(T.common.remove, role: .destructive) { remove(download) }.tint(.red) }
    }

    private func row(_ series: DownloadedSeries) -> some View {
        Button { app.show(series.item.id, of: series.tracker) } label: {
            HStack(spacing: Sizes.gap) {
                Cover(url: series.item.cover, width: Sizes.cover, isMature: series.item.mature)
                VStack(alignment: .leading, spacing: Sizes.lines) {
                    Text(series.item.title).font(.subheadline.weight(.semibold)).lineLimit(2)
                    let size = "\(T.counts.chapters(series.chapters.count)) · \(size(series.size))"
                    Text(app.downloads.saveProgress[series.id] ?? size).font(.footnote).monospacedDigit().foregroundStyle(muted)
                }
                Spacer(minLength: 0)
            }
            .contentShape(.rect)
        }
        .foregroundStyle(isOnPage ? palette.text : .primary)
        .swipeActions { Button(T.common.delete, role: .destructive) { remove(series) }.tint(.red) }
        .seriesMenu(isOnPage && series.tracker == app.tracker?.id ? series.item : nil) {
            // Others know it by another id, and the settings lie over what the menu opens.
            if isOnPage, series.tracker == app.tracker?.id {
                SeriesMenu(item: series.item)
                Divider()
            }
            Button(T.downloads.saveAsCbz, systemImage: "square.and.arrow.down") { (seriesToExport, pickerKind) = (series, .folder) }
            RemoveButton(T.downloads.removeDownloads, symbol: "arrow.down.circle.dotted") { remove(series) }
        }
    }
    private var muted: Color { isOnPage ? palette.muted : .secondary }

    private func remove(_ download: Download) {
        app.downloads.remove(tracker: download.tracker, series: download.item.id, chapters: [download.chapter])
    }
    private func remove(_ series: DownloadedSeries) {
        app.downloads.remove(tracker: series.tracker, series: series.item.id, chapters: series.chapters.map(\.chapter))
    }

    private func line(_ download: Download) -> some View {
        VStack(alignment: .leading, spacing: Sizes.lines) {
            Text(download.item.title).font(.subheadline.weight(.semibold)).lineLimit(1)
            HStack {
                Text(download.name)
                Spacer()
                if case .downloading = download.state { Text(T.counts.of(number: download.downloadedPageCount, total: download.pageCount)).monospacedDigit() }
            }
            .font(.footnote).foregroundStyle(muted)
            if let problem = download.state.problem { Text(problem.summary).font(.footnote).foregroundStyle(download.state.isWaiting ? AnyShapeStyle(muted) : AnyShapeStyle(.red)) }
        }
        .multilineTextAlignment(.leading)
        .foregroundStyle(isOnPage ? palette.text : .primary)
    }
}
