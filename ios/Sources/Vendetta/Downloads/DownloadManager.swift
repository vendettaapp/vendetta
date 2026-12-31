import Observation
import SwiftUI
import UIKit
import VendettaCore

/// Works through the core's queue: chapters to download, and sources to find. The core decides what comes next.
// parity: downloads, downloads.pause, downloads.order, downloads.queue
@Observable
final class DownloadManager {
    /// Goes up when the queue or a download changes.
    private(set) var revision = 0
    private(set) var isRunning = false
    /// Why no chapter is downloaded although some are pending.
    private(set) var pauseReason: String?
    /// Whether pending downloads could continue if the user allowed mobile data.
    private(set) var needsMobileDataPermission = false
    private let core: Vendetta
    @ObservationIgnored private let workLoop = WorkLoop()
    @ObservationIgnored private var isStopped = false
    @ObservationIgnored private var retryJob: Task<Void, Never>?
    @ObservationIgnored private var activityStart: Task<Void, Never>?
    @ObservationIgnored private var deviceObservers: [any NSObjectProtocol] = []

    init(core: Vendetta) {
        self.core = core
        Connection.onInterfaceChange.withLock { $0 = { core.onNetworkChanged() } }
        Connection.shared.onChange = { [weak self] in self?.run("the connection changed") }
        // Stays on while the app runs. The battery in the reader needs it, too.
        UIDevice.current.isBatteryMonitoringEnabled = true
        deviceObservers = [UIDevice.batteryStateDidChangeNotification, ProcessInfo.thermalStateDidChangeNotification].map { name in
            NotificationCenter.default.addObserver(forName: name, object: nil, queue: .main) { [weak self] _ in
                MainActor.assumeIsolated { if Self.isCharging || !DeviceLoad.isHot { self?.run(name == UIDevice.batteryStateDidChangeNotification ? "the charger was connected or removed" : "the temperature changed") } }
            }
        }
    }
    isolated deinit { deviceObservers.forEach(NotificationCenter.default.removeObserver) }

    private static var isCharging: Bool { [.charging, .full].contains(UIDevice.current.batteryState) }
    /// iOS takes about 25 ms to say it, and this is asked for every few pages.
    @ObservationIgnored private var freeSpace: (bytes: UInt64?, asked: ContinuousClock.Instant)?
    var freeBytes: UInt64? {
        if freeSpace.map({ $0.asked.duration(to: .now) > .seconds(10) }) ?? true { freeSpace = (Device.freeSpace, .now) }
        return freeSpace?.bytes
    }
    private var deviceConditions: DeviceConditions {
        DeviceConditions(isOffline: Connection.isOffline, isMetered: Connection.shared.isExpensive, isHot: DeviceLoad.isHot, isCharging: Self.isCharging,
                       freeBytes: freeBytes, isReading: AppModel.shared?.reader != nil)
    }

    @ObservationIgnored private let cachedOverview = Memoized<String, DownloadOverview>()
    @ObservationIgnored private let cachedStates = Memoized<String, [String: DownloadState]>()
    @ObservationIgnored private let cachedIsPaused = Memoized<Int, Bool>()

    /// What failed, what waits, and what is here.
    func overview(isAboutSpace: Bool) -> DownloadOverview {
        cachedOverview.value(for: "\(revision) \(isAboutSpace)") {
            core.logErrors { try $0.downloadOverview(isAboutSpace: isAboutSpace) } ?? DownloadOverview(failed: [], waiting: [], completed: [], size: 0, canRetryWaiting: false)
        }
    }
    func states(_ tracker: String, _ series: String) -> [String: DownloadState] {
        cachedStates.value(for: "\(revision) \(tracker) \(series)") { core.logErrors { try $0.downloadStates(tracker: tracker, series: series) } ?? [:] }
    }
    /// Read downloads that can be removed. Nil when there are none.
    // parity: downloads.space
    private(set) var finishedDownloads: RemovableDownloads?
    /// Downloads of series that no library has. Nil when there are none.
    // parity: downloads.not-in-library
    private(set) var downloadsNotInLibrary: RemovableDownloads?
    func loadRemovableDownloads() async {
        let found = try? await core.runInBackground { core in (core.logErrors { try $0.finishedDownloads() }, core.logErrors { try $0.downloadsNotInLibrary() }) }
        if Task.isCancelled { return }
        (finishedDownloads, downloadsNotInLibrary) = (found?.0 ?? nil, found?.1 ?? nil)
    }
    func removeFinished() { removeInBackground { try $0.removeFinishedDownloads() } }
    func removeNotInLibrary() { removeInBackground { try $0.removeDownloadsNotInLibrary() } }
    private func removeInBackground(_ work: @escaping @Sendable (Vendetta) throws -> Void) {
        Task {
            do { try await core.runInBackground(work) } catch { error.core.tell() }
            onRemoved()
        }
    }
    /// The space is asked for again, or the next download could still be refused for the lack of it.
    private func onRemoved() {
        freeSpace = nil
        revision += 1
    }
    /// For changes that the core made to the downloads by itself.
    func refresh() { revision += 1 }

    func add(_ chapters: [Chapter], of item: SeriesItem, tracker: String) {
        guard core.showErrors({ try $0.downloadChapters(tracker: tracker, item: item, chapters: chapters) }) != nil else { return }
        revision += 1
        run("the user added chapters", isRequested: true)
    }
    /// For chapters of which only the ids are known.
    func add(released chapters: [String], of item: SeriesItem, tracker: String) {
        Task {
            do { try await core.downloadReleasedChapters(tracker: tracker, item: item, chapters: chapters) } catch { return error.core.tell() }
            revision += 1
            run("the user added new chapters", isRequested: true)
        }
    }
    /// Downloads the next chapters of each of these series, or all unread ones.
    func add(_ series: [String], _ chapters: AutoDownload, tracker: String) {
        guard core.showErrors({ try $0.downloadSeries(tracker: tracker, series: series, chapters: chapters) }) != nil else { return }
        run("the user added chapters of several series", isRequested: true)
    }
    func remove(tracker: String? = nil, series: String? = nil, chapters: [String] = []) {
        core.showErrors { try $0.removeDownloads(tracker: tracker, series: series, chapters: chapters) }
        onRemoved()
    }
    /// Whether the user has paused the downloads.
    var isPaused: Bool { cachedIsPaused.value(for: revision) { core.logErrors { try $0.areDownloadsPaused() } ?? false } }
    func setPaused(_ isPaused: Bool) {
        core.showErrors { try $0.setDownloadsPaused(paused: isPaused) }
        revision += 1
        if !isPaused { run("the user continued downloads", isRequested: true) }
    }
    /// Allows mobile data, but only for the downloads that are pending now.
    // parity: downloads.mobile-once
    func useMobileData() {
        core.showErrors { try $0.allowMobileDataOnce() }
        run("the user allowed mobile data once", isRequested: true)
    }
    func cancelAll() {
        core.showErrors { try $0.cancelDownloads() }
        revision += 1
    }
    func prioritize(_ download: Download) {
        core.showErrors { try $0.prioritizeDownload(tracker: download.tracker, series: download.item.id, chapter: download.chapter) }
        revision += 1
    }
    /// Downloads the chapters that are missing for series with auto-download.
    // parity: downloads.keep-ready
    func queueAutoDownloads(_ tracker: String) { Task { await runAutoDownloads(tracker) } }
    func runAutoDownloads(_ tracker: String) async {
        do { try await core.runInBackground { try $0.queueAutoDownloads(tracker: tracker) } } catch { Logbook.add(.problem, .downloads, "Couldn't look for what to download: \(error.logText)") }
        // iOS may have ended the check in the background that this is part of.
        guard !Task.isCancelled else { return }
        // Also for downloads that were pending before.
        run("the library was checked for chapters to download")
    }
    /// The progress or the result of saving chapters to a folder, by series.
    private(set) var saveProgress: [String: String] = [:]
    /// Writes downloaded chapters into a folder outside of the app.
    // parity: downloads.save
    func save(_ series: DownloadedSeries, to folder: URL) {
        let (key, chapters) = (series.key, series.chapters)
        let isScoped = folder.startAccessingSecurityScopedResource()
        Task {
            do {
                for (index, chapter) in chapters.enumerated() {
                    saveProgress[key] = T.downloads.saving(number: index + 1, total: chapters.count)
                    let path = folder.path(percentEncoded: false)
                    _ = try await core.runInBackground { try $0.saveChapter(tracker: series.tracker, series: series.item.id, chapter: chapter, folder: path) }
                }
                saveProgress[key] = T.downloads.saved(chapters.count)
            } catch {
                saveProgress[key] = nil
                error.core.tell()
            }
            if isScoped { folder.stopAccessingSecurityScopedResource() }
        }
    }
    func retry() {
        core.showErrors { try $0.retryDownloads() }
        revision += 1
        run("the user tries failed downloads again", isRequested: true)
    }
    /// Asks failed sources again, after the user has fixed something about them.
    func retrySources() {
        core.showErrors { try $0.retrySources() }
        run("failed sources are asked again")
    }
    /// Removes read downloads after a chapter was closed, if the user wants that.
    func cleanUpAfterReading(_ tracker: String, _ series: String) {
        core.logErrors { try $0.cleanUpAfterReading(tracker: tracker, series: series) }
        onRemoved()
    }

    /// Stops because another library opens. The current step still finishes.
    func stop() {
        isStopped = true
        retryJob?.cancel()
        activityStart?.cancel()
        if #available(iOS 26, *), isRunning { DownloadActivity.shared.end(isDone: false) }
    }

    /// `reason` is for the log, in English. `isRequested` is whether the user did it just now.
    func run(_ reason: String, isRequested: Bool = false) {
        guard !isStopped else { return }
        if isRequested { startActivitySoon() }
        // The caller may have added downloads.
        revision += 1
        retryJob?.cancel()
        guard workLoop.request() else { return }
        isRunning = true
        core.beginWork(reason: reason)
        // The chapter at hand may still finish when the app leaves the screen.
        let awake = BackgroundTime()
        Task {
            var end: RoundEnd
            repeat {
                workLoop.beginRound()
                await runWorkers()
                end = workLoop.endRound()
            } while end.runsAgain
            isRunning = false
            if let seconds = end.retryAfterSeconds { scheduleRetry(in: seconds) }
            revision += 1
            activityStart?.cancel()
            // After a stop, the activity may belong to another library.
            if #available(iOS 26, *), !isStopped { DownloadActivity.shared.end(isDone: pauseReason == nil) }
            awake.end()
        }
    }
    /// The first page of a slow source can take longer than the user stays, and iOS only allows the activity while the app is open. If nothing
    /// can be downloaded now, such as without Wi-Fi, the work has ended by then.
    private func startActivitySoon() {
        guard #available(iOS 26, *) else { return }
        activityStart?.cancel()
        activityStart = Task {
            guard (try? await Task.sleep(for: .milliseconds(500))) != nil else { return }
            if isRunning, !isPaused { DownloadActivity.shared.beginRequested(overview(isAboutSpace: false).waiting) }
        }
    }
    private func runWorkers() async {
        (pauseReason, needsMobileDataPermission) = (nil, false)
        await withTaskGroup { group in
            for _ in 0..<workLoop.workerCount() { group.addTask { await self.runWorker() } }
        }
    }
    private func runWorker() async {
        do {
            while !isStopped {
                let step = try await core.runPendingWork(device: deviceConditions)
                guard step.hasMoreWork else {
                    (pauseReason, needsMobileDataPermission) = (step.waitingReason, step.needsMobileDataPermission)
                    return workLoop.workerEnded(result: step)
                }
                guard step.didWork else { continue }
                revision += 1
                if step.hasLinkedSource { AppModel.shared?.linksChanged() }
                if #available(iOS 26, *), !isStopped {
                    let total = DownloadActivity.shared.total
                    let progress = try? await core.runInBackground { core in core.logErrors { try $0.downloadProgress(total: total) } }
                    if !isStopped, let progress = progress ?? nil { DownloadActivity.shared.update(progress) }
                }
            }
        } catch {
            // The core has logged why.
            pauseReason = error.isCancellation ? nil : error.core.short
        }
    }
    /// Runs again after some seconds, when a source that was down may be asked again.
    private func scheduleRetry(in seconds: UInt32) {
        retryJob?.cancel()
        retryJob = Task { [weak self] in
            guard (try? await Task.sleep(for: .seconds(seconds))) != nil else { return }
            self?.run("the wait after an error is over")
        }
    }
}
