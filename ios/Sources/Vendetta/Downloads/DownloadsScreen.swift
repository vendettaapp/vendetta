import SwiftUI
import VendettaCore

struct DownloadsScreen: View {
    var row: String?
    @Environment(AppModel.self) private var app
    @Environment(AppSettings.self) private var settings

    var body: some View {
        SettingsForm(kind: .page(.downloads), row: row) { DownloadRows() }
            .task(id: [app.downloads.revision, app.historyRevision, app.library?.revision ?? 0, settings.revision]) { await app.downloads.loadRemovableDownloads() }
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
            .task(id: [app.downloads.revision, app.historyRevision, app.library?.revision ?? 0, settings.revision]) { await app.downloads.loadRemovableDownloads() }
            .pageList()
            .themedBackground(palette)
            .overlay {
                if app.downloads.overview(isAboutSpace: false).isEmpty { ContentUnavailableView(T.downloads.noDownloads, systemImage: "arrow.down.circle", description: Text(T.downloads.holdAChapterInA)) }
            }
            .tabTitle(T.downloads.downloads, tracker: tracker)
    }
}

/// What failed, what waits, then what is here.
private struct DownloadRows: View {
    /// Between a tracker's pages, and not in the settings.
    var isOnPage = false
    @State private var confirmsDelete = false
    @State private var confirmsCancel = false
    @State private var confirmsDeleteFinished = false
    @State private var confirmsDeleteNotInLibrary = false
    /// The series whose chapters go to the folder that is picked.
    @State private var seriesToExport: DownloadedSeries?
    @State private var pickerKind: PickerKind?
    /// Where something can be done about a source that doesn't work.
    @State private var sheet: AppSheet?
    @Environment(\.palette) private var palette
    @Environment(AppModel.self) private var app

    var body: some View {
        let downloads = app.downloads
        let isPaused = downloads.isPaused
        // In the settings it's about space, on a page about what to read.
        let overview = downloads.overview(isAboutSpace: !isOnPage)
        let (failed, waiting, done) = (overview.failed, overview.waiting, overview.completed)
        let read = done.isEmpty ? nil : downloads.finishedDownloads
        let notInLibrary = done.isEmpty ? nil : downloads.downloadsNotInLibrary
        // A source that doesn't answer is named in the rows it holds up already.
        let pause = isPaused || waiting.contains { $0.state.problem?.summary == downloads.pauseReason } ? nil : downloads.pauseReason
        Group {
            if isOnPage {
                if !failed.isEmpty {
                    ListHeading(title: T.downloads.failed, count: failed.count).pagePart(top: 12, bottom: 10)
                    HStack(spacing: 10) {
                        button(T.common.tryAgain, "arrow.clockwise") { downloads.retry() }
                        if waiting.isEmpty { cancelling(button(T.downloads.cancelAll, "xmark") { confirmsCancel = true }) }
                    }
                    .padding(.horizontal, Sizes.margin).pagePart(bottom: 6)
                    ForEach(Array(failed.enumerated()), id: \.element) { index, download in row(download).pageRow(index, palette) }
                }
                if !waiting.isEmpty {
                    ListHeading(title: isPaused ? T.downloads.paused : T.downloads.waiting, count: waiting.count).pagePart(top: failed.isEmpty ? 12 : 28, bottom: 10)
                    HStack(spacing: 10) {
                        button(isPaused ? T.downloads.resume : T.downloads.pause, isPaused ? "play" : "pause") { downloads.setPaused(!isPaused) }
                        if overview.canRetryWaiting { button(T.common.tryAgain, "arrow.clockwise") { downloads.retry() } }
                        cancelling(button(T.downloads.cancelAll, "xmark") { confirmsCancel = true })
                    }
                    .padding(.horizontal, Sizes.margin).pagePart(bottom: 6)
                    if let pause { Text(pause).font(.footnote).foregroundStyle(palette.muted).padding(.horizontal, Sizes.margin).pagePart(top: 4, bottom: 4) }
                    if !isPaused, downloads.needsMobileDataPermission { button(T.downloads.useMobileDataOnce, "antenna.radiowaves.left.and.right") { downloads.useMobileData() }.padding(.horizontal, Sizes.margin).pagePart(top: 4, bottom: 6) }
                    ForEach(Array(waiting.enumerated()), id: \.element) { index, download in row(download).pageRow(index, palette) }
                }
                if !done.isEmpty {
                    ListHeading(title: T.downloads.onThisDevice, count: done.count).pagePart(top: failed.isEmpty && waiting.isEmpty ? 12 : 28, bottom: 2)
                    ForEach(Array(done.enumerated()), id: \.element.key) { index, series in row(series).pageRow(index, palette) }
                    VStack(spacing: 10) {
                        if let read { deletingRead(button(T.downloads.deleteReadChapters, "trash") { confirmsDeleteFinished = true }, read) }
                        if let notInLibrary { deletingNotInLibrary(button(T.downloads.deleteNotInLibrary, "trash") { confirmsDeleteNotInLibrary = true }, notInLibrary) }
                        deleting(button(T.downloads.deleteAllDownloads, "trash") { confirmsDelete = true })
                    }
                    .padding(.horizontal, Sizes.margin).pagePart(top: 20, bottom: 20)
                }
            } else {
                if !failed.isEmpty {
                    SwiftUI.Section {
                        Button(T.common.tryAgain) { downloads.retry() }
                        if waiting.isEmpty { cancelling(Button(T.downloads.cancelAll, role: .destructive) { confirmsCancel = true }) }
                        ForEach(failed, id: \.self) { row($0) }
                    } header: { Text(T.downloads.failed).muted() }
                }
                if !waiting.isEmpty {
                    SwiftUI.Section {
                        Button(isPaused ? T.downloads.resume : T.downloads.pause) { downloads.setPaused(!isPaused) }
                        if !isPaused, downloads.needsMobileDataPermission { Button(T.downloads.useMobileDataOnce) { downloads.useMobileData() } }
                        if overview.canRetryWaiting { Button(T.common.tryAgain) { downloads.retry() } }
                        cancelling(Button(T.downloads.cancelAll, role: .destructive) { confirmsCancel = true })
                        ForEach(waiting, id: \.self) { row($0) }
                    } header: { Text(isPaused ? T.downloads.paused : T.downloads.waiting).muted() } footer: { if let pause { Text(pause).muted() } }
                }
                if !done.isEmpty {
                    SwiftUI.Section { ForEach(done, id: \.key) { row($0) } } header: { Text(T.downloads.onThisDevice).muted() } footer: {
                        if let free = downloads.freeBytes { Text(T.downloads.space(free: size(free), used: size(overview.size))).muted() }
                    }
                    SwiftUI.Section {
                        if let read { deletingRead(Button(T.downloads.deleteReadChapters, role: .destructive) { confirmsDeleteFinished = true }, read) }
                        if let notInLibrary { deletingNotInLibrary(Button(T.downloads.deleteNotInLibrary, role: .destructive) { confirmsDeleteNotInLibrary = true }, notInLibrary) }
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
        .background { FilePicker(picks: $pickerKind) { if let seriesToExport { app.downloads.save(seriesToExport, to: $1[0]) } } }
    }

    private func deletingRead(_ button: some View, _ read: RemovableDownloads) -> some View {
        button.confirmationDialog(T.downloads.deleteReadQuestion(read.chapterCount), isPresented: $confirmsDeleteFinished, titleVisibility: .visible) {
            Button(T.common.delete, role: .destructive) { app.downloads.removeFinished() }
        } message: { Text(T.downloads.thisFrees(size: size(read.size))) }
    }
    private func deletingNotInLibrary(_ button: some View, _ downloads: RemovableDownloads) -> some View {
        button.confirmationDialog(T.downloads.deleteNotInLibraryQuestion(downloads.chapterCount), isPresented: $confirmsDeleteNotInLibrary, titleVisibility: .visible) {
            Button(T.common.delete, role: .destructive) { app.downloads.removeNotInLibrary() }
        } message: { Text(T.downloads.thisFrees(size: size(downloads.size))) }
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

    private func row(_ download: Download) -> some View {
        Menu {
            // parity: downloads.queue-ways
            if let step = download.state.problem?.suggestedAction { Button(step.label, systemImage: "arrow.up.forward.square") { sheet = step.target.take() } }
            if download.canPrioritize {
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
                    Text(app.downloads.saveProgress[series.key] ?? size).font(.footnote).monospacedDigit().foregroundStyle(palette.muted)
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

    private func remove(_ download: Download) {
        app.downloads.remove(tracker: download.tracker, series: download.item.id, chapters: [download.chapter])
    }
    private func remove(_ series: DownloadedSeries) {
        app.downloads.remove(tracker: series.tracker, series: series.item.id, chapters: series.chapters)
    }

    private func line(_ download: Download) -> some View {
        VStack(alignment: .leading, spacing: Sizes.lines) {
            Text(download.item.title).font(.subheadline.weight(.semibold)).lineLimit(1)
            LabelValueLayout {
                Text(download.name).frame(maxWidth: .infinity, alignment: .leading)
                if let progress = download.progressText { Text(progress).monospacedDigit() }
            }
            .font(.footnote).foregroundStyle(palette.muted)
            if let problem = download.state.problem { Text(problem.summary).font(.footnote).foregroundStyle(download.state.isWaiting ? AnyShapeStyle(palette.muted) : AnyShapeStyle(.red)) }
        }
        .multilineTextAlignment(.leading)
        .foregroundStyle(isOnPage ? palette.text : .primary)
    }
}

extension DownloadOverview {
    var isEmpty: Bool { failed.isEmpty && waiting.isEmpty && completed.isEmpty }
}
extension DownloadedSeries {
    var key: String { "\(tracker) \(item.id)" }
}
