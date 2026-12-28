import BackgroundTasks
import SwiftUI
import VendettaCore

/// Lets downloads go on while the app is away. The system shows how far they are, in the Dynamic Island and on the Lock Screen.
// parity: downloads.activity
@available(iOS 26, *)
final class DownloadActivity {
    static let shared = DownloadActivity()
    /// iOS only allows it under the app's own ID, which most signing tools change. They can change it in Info.plist too.
    private static let id = (Bundle.main.object(forInfoDictionaryKey: "BGTaskSchedulerPermittedIdentifiers") as? [String])?.first { $0.hasSuffix(".downloads") } ?? "party.cleo.vendetta.downloads"
    private var task: BGContinuedProcessingTask?
    private var isRegistered = false
    private var isRunning = false
    /// When the last one ended without being done. iOS vibrates for each, so a source that keeps failing must not start one after the other.
    private var lastFailure: Date?
    /// Chapters that were already done don't count.
    private var total = 0
    private static var genericTitles: (title: String, text: String) { (T.downloads.downloading, T.downloads.gettingReady) }
    private var lastTitles = genericTitles

    private func begin() {
        guard !isRunning, UIApplication.shared.applicationState == .active else { return }
        (isRunning, total, lastTitles) = (true, 0, Self.genericTitles)
        if !isRegistered {
            isRegistered = BGTaskScheduler.shared.register(forTaskWithIdentifier: Self.id, using: .main) { task in
                MainActor.assumeIsolated { self.started(task) }
            }
        }
        // Within LiveContainer iOS knows nothing of this app. Downloads then wait for the app.
        guard isRegistered else { return Logbook.add(.warning, .downloads, "iOS doesn't know the download activity, so downloads need the app to be open") }
        let request = BGContinuedProcessingTaskRequest(identifier: Self.id, title: lastTitles.title, subtitle: lastTitles.text)
        do {
            try BGTaskScheduler.shared.submit(request)
            Logbook.add(.normal, .downloads, "Asked iOS for a download activity")
        } catch {
            Logbook.add(.warning, .downloads, "iOS allows no download activity, so downloads need the app to be open: \(error.logText)")
        }
    }

    private func started(_ task: BGTask) {
        // iOS may only now start one that was requested for earlier downloads. Every one has to be ended.
        guard isRunning, self.task == nil, let task = task as? BGContinuedProcessingTask else { return task.setTaskCompleted(success: true) }
        self.task = task
        Logbook.add(.normal, .downloads, "The download activity begins")
        task.progress.totalUnitCount = 100
        // Whatever was downloaded stays, and the rest waits for the app.
        let id = ObjectIdentifier(task)
        task.expirationHandler = { [weak self] in
            Task { @MainActor in self?.expired(id) }
        }
    }

    private func expired(_ id: ObjectIdentifier) {
        // Another one may have begun meanwhile.
        guard let task, ObjectIdentifier(task) == id else { return }
        Logbook.add(.warning, .downloads, "iOS or the user ended the download activity while the app is \(UIApplication.shared.applicationState == .active ? "open" : "in the background")")
        guard UIApplication.shared.applicationState == .active else { return end(isDone: false) }
        // The user stopped it. The app is open and loads the rest, but the activity must not come back at once.
        task.setTaskCompleted(success: false)
        self.task = nil
    }

    /// For downloads that the user has just asked for. All others only get an activity once something is loading.
    func beginRequested(_ all: [Download]) {
        if all.contains(where: { $0.state.isLoading || $0.state == .queued(reason: nil) }) { begin() }
    }

    /// `isNamed` is whether others may see which series it is.
    func update(_ all: [Download], isNamed: Bool) {
        let open = all.filter { if case .failed = $0.state { false } else { $0.state != .completed } }
        // The queue does other things too, and there may be nothing to fetch.
        if let loading = open.first(where: \.state.isLoading), lastFailure.map({ loading.downloadedPageCount > 0 && abs($0.timeIntervalSinceNow) > 60 }) ?? true { begin() }
        total = max(total, open.count)
        guard let task, total > 0 else { return }
        let current = open.first(where: \.state.isLoading)
        let part = current.map { Double($0.downloadedPageCount) / Double(max($0.pageCount, 1)) } ?? 0
        task.progress.completedUnitCount = Int64((Double(total - open.count) + part) / Double(total) * 100)
        guard let current else { return }
        let number = total - open.count + 1
        let next = if !isNamed { (T.downloads.downloading, T.counts.of(number: number, total: total)) }
            else { (current.item.title, total == 1 ? current.name : T.downloads.progress(chapter: current.name, number: number, total: total)) }
        guard lastTitles != next else { return }
        lastTitles = next
        task.updateTitle(lastTitles.title, subtitle: lastTitles.text)
    }

    func end(isDone: Bool) {
        if isRunning { lastFailure = isDone ? nil : .now }
        if task != nil { Logbook.add(.normal, .downloads, "The download activity ends, \(isDone ? "all is done" : "something is left")") }
        isRunning = false
        task?.setTaskCompleted(success: isDone)
        task = nil
        if isRegistered { BGTaskScheduler.shared.cancel(taskRequestWithIdentifier: Self.id) }
    }
}
