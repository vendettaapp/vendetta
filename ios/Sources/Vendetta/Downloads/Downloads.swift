import Observation
import SwiftUI
import VendettaCore

/// Keeps fetching chapters that wait for it, one after the other. What to do is the core's part.
// parity: downloads, downloads.pause, downloads.order
@Observable
final class Downloads {
    /// Goes up with every step.
    private(set) var changes = 0
    private(set) var isRunning = false
    /// Why nothing happens although chapters wait.
    private(set) var pause: String?
    private let core: Vendetta
    @ObservationIgnored private var again = false
    @ObservationIgnored private var hasEnded = false

    init(core: Vendetta) {
        self.core = core
        Connection.shared.changed = { [weak self] in self?.run() }
    }

    @ObservationIgnored private let knownAll = Remembered<Int, [Download]>()
    @ObservationIgnored private let knownStates = Remembered<String, [String: DownloadState]>()
    @ObservationIgnored private let knownPaused = Remembered<Int, Bool>()

    /// What waits and what is here.
    var all: [Download] { knownAll.value(for: changes) { (try? core.downloads()) ?? [] } }
    func states(_ tracker: String, _ series: String) -> [String: DownloadState] {
        knownStates.value(for: "\(changes) \(tracker) \(series)") { (try? core.downloadStates(tracker: tracker, series: series)) ?? [:] }
    }
    /// The core may have changed them by itself.
    func changed() { changes += 1 }

    func add(_ chapters: [Chapter], of item: SeriesItem, tracker: String) {
        core.attempt { try $0.downloadChapters(tracker: tracker, item: item, chapters: chapters) }
        changes += 1
        run()
    }
    func remove(tracker: String? = nil, series: String? = nil, chapters: [String] = []) {
        core.attempt { try $0.removeDownloads(tracker: tracker, series: series, chapters: chapters) }
        changes += 1
    }
    /// By the reader, until they go on.
    var isPaused: Bool { knownPaused.value(for: changes) { (try? core.downloadsPaused()) ?? false } }
    func setPaused(_ isPaused: Bool) {
        core.attempt { try $0.pauseDownloads(paused: isPaused) }
        changes += 1
        if !isPaused { run() }
    }
    func cancelAll() {
        core.attempt { try $0.cancelDownloads() }
        changes += 1
    }
    func first(_ download: Download) {
        core.attempt { try $0.downloadNext(tracker: download.tracker, series: download.item.id, chapter: download.chapter) }
        changes += 1
    }
    /// Gets what is missing of series that should always have chapters here.
    func keepReady(_ tracker: String) {
        Task { if (try? await core.keepReady(tracker: tracker)) == true { changes += 1; run() } }
    }
    func retry() {
        core.attempt { try $0.retryDownloads() }
        changes += 1
        run()
    }
    /// After a chapter was closed.
    func tidy(_ tracker: String, _ series: String) {
        try? core.removeReadDownloads(tracker: tracker, series: series)
        changes += 1
    }

    /// Another library opens. The chapter at hand still finishes.
    func stop() { hasEnded = true }

    func run() {
        // Whoever calls this may have added some.
        changes += 1
        guard !isRunning else { return again = true }
        isRunning = true
        // The chapter at hand may still finish when the app leaves the screen.
        let awake = StayAwake()
        if #available(iOS 26, *) { DownloadActivity.shared.begin() }
        Task {
            repeat {
                again = false
                await work()
            } while again
            isRunning = false
            changes += 1
            if #available(iOS 26, *) { DownloadActivity.shared.end(isDone: pause == nil) }
            awake.end()
        }
    }
    private func work() async {
        pause = nil
        do {
            while !hasEnded {
                if Connection.shared.isExpensive, !AppSettings.shared.downloadsOnMobile { return pause = T.downloads.waitingForWiFi }
                guard try await core.continueDownloads() else { return }
                changes += 1
                if #available(iOS 26, *) { DownloadActivity.shared.update(all) }
            }
        } catch {
            pause = error.isCancellation ? nil : error.core.detail
        }
    }
}
