import BackgroundTasks
import SwiftUI
import VendettaCore

/// Lets downloads go on while the app is away. The system shows how far they are, in the Dynamic Island and on the Lock Screen.
// parity: downloads.activity
@available(iOS 26, *)
final class DownloadActivity {
    static let shared = DownloadActivity()
    private static let id = "party.cleo.vendetta.downloads"
    private var task: BGContinuedProcessingTask?
    private var isRegistered = false
    private var isRunning = false
    /// Chapters that were already done don't count.
    private var total = 0
    private var last = (title: T.downloads.downloading, text: T.downloads.gettingReady)

    func begin() {
        guard !isRunning, UIApplication.shared.applicationState == .active else { return }
        (isRunning, total) = (true, 0)
        if !isRegistered {
            isRegistered = BGTaskScheduler.shared.register(forTaskWithIdentifier: Self.id, using: .main) { task in
                MainActor.assumeIsolated { self.started(task) }
            }
        }
        // Within LiveContainer the system knows nothing of this app.
        guard isRegistered else { return }
        let request = BGContinuedProcessingTaskRequest(identifier: Self.id, title: last.title, subtitle: last.text)
        do { try BGTaskScheduler.shared.submit(request) } catch { Device.logger.error("downloads stay in the app: \(error, privacy: .public)") }
    }

    private func started(_ task: BGTask) {
        guard isRunning, let task = task as? BGContinuedProcessingTask else { return task.setTaskCompleted(success: true) }
        self.task = task
        task.progress.totalUnitCount = 100
        // Whatever was downloaded stays, and the rest waits for the app.
        task.expirationHandler = { [weak self] in
            Task { @MainActor in self?.end(isDone: false) }
        }
    }

    func update(_ all: [Download]) {
        let open = all.filter { if case .failed = $0.state { false } else { $0.state != .done } }
        total = max(total, open.count)
        guard let task, total > 0 else { return }
        let current = open.first { if case .loading = $0.state { true } else { false } }
        let part = current.map { Double($0.done) / Double(max($0.pages, 1)) } ?? 0
        task.progress.completedUnitCount = Int64((Double(total - open.count) + part) / Double(total) * 100)
        guard let current else { return }
        let text = total == 1 ? current.name : T.downloads.progress(chapter: current.name, number: total - open.count + 1, total: total)
        guard last != (current.item.title, text) else { return }
        last = (current.item.title, text)
        task.updateTitle(last.title, subtitle: last.text)
    }

    func end(isDone: Bool) {
        isRunning = false
        task?.setTaskCompleted(success: isDone)
        task = nil
        if isRegistered { BGTaskScheduler.shared.cancel(taskRequestWithIdentifier: Self.id) }
    }
}
