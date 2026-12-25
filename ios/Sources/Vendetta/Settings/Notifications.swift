import BackgroundTasks
import UIKit
import UserNotifications
import VendettaCore

/// Tells about chapters that came out while the app is closed. What counts as new is the core's part.
// parity: notifications
final class Notifications: NSObject, UNUserNotificationCenterDelegate {
    static let shared = Notifications()
    private static let task = "party.cleo.vendetta.chapters"
    private var center: UNUserNotificationCenter { .current() }

    /// Has to happen before the app has finished launching.
    func start() {
        center.delegate = self
        BGTaskScheduler.shared.register(forTaskWithIdentifier: Self.task, using: .main) { task in
            MainActor.assumeIsolated { self.run(task) }
        }
    }

    /// Asks iOS for a moment later on. It alone decides when that is.
    func schedule() {
        // What is planned is for the reader's own library.
        guard !Demo.isOn else { return }
        guard AppSettings.shared.notifiesChapters else { return BGTaskScheduler.shared.cancel(taskRequestWithIdentifier: Self.task) }
        let request = BGAppRefreshTaskRequest(identifier: Self.task)
        request.earliestBeginDate = .now.addingTimeInterval(3600)
        do { try BGTaskScheduler.shared.submit(request) } catch { Device.logger.error("no checks in the background: \(error, privacy: .public)") }
    }

    /// Asks the reader when they never decided. Throws when the app may not send any.
    func ask() async throws(CoreError) {
        let isAllowed: Bool
        do { isAllowed = try await center.requestAuthorization(options: [.alert, .sound]) } catch {
            throw .Internal(reason: T.notifications.theSystemDoesntLetThis)
        }
        guard isAllowed else { throw .Internal(reason: T.notifications.notificationsAreTurnedOffFor) }
    }

    private func run(_ task: BGTask) {
        let work = Task {
            await check()
            task.setTaskCompleted(success: !Task.isCancelled)
        }
        task.expirationHandler = { work.cancel() }
    }

    private func check() async {
        guard case .success(let app) = await Opened.shared.start() else { return }
        guard !Demo.isOn else { return }
        // The settings are only known now.
        schedule()
        guard AppSettings.shared.notifiesChapters else { return }
        for tracker in app.trackers where tracker.account != nil {
            do {
                for new in try await app.core.newChapters(tracker: tracker.id) { try await send(new, tracker.id) }
            } catch { Device.logger.error("couldn't look for new chapters: \(error, privacy: .public)") }
        }
    }

    private func send(_ new: NewChapters, _ tracker: String) async throws {
        let content = UNMutableNotificationContent()
        content.title = new.title
        content.body = new.text
        content.sound = .default
        content.threadIdentifier = "chapters"
        content.userInfo = ["tracker": tracker, "series": new.item.id]
        // A later one about the same series takes its place.
        try await center.add(UNNotificationRequest(identifier: "\(tracker) \(new.item.id)", content: content, trigger: nil))
    }

    func userNotificationCenter(_ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse) async {
        let info = response.notification.request.content.userInfo
        guard let tracker = info["tracker"] as? String, let series = info["series"] as? String else { return }
        guard !Demo.isOn else { return }
        // The tap may be what started the app.
        if case .success(let app) = await Opened.shared.start() { app.show(series, of: tracker) }
    }
    func userNotificationCenter(_ center: UNUserNotificationCenter, willPresent notification: UNNotification) async -> UNNotificationPresentationOptions { [.banner, .list] }
}
