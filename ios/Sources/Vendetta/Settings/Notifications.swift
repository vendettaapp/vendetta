import BackgroundTasks
import os
import UIKit
import UserNotifications
import VendettaCore

/// Tells about chapters that came out while the app is closed. What counts as new is the core's part.
// parity: notifications
final class Notifications: NSObject, UNUserNotificationCenterDelegate {
    static let shared = Notifications()
    private static let task = "party.cleo.vendetta.chapters"
    private static let markReadActionId = "read"
    private var center: UNUserNotificationCenter { .current() }

    /// Has to happen before the app has finished launching.
    func start() {
        center.delegate = self
        BGTaskScheduler.shared.register(forTaskWithIdentifier: Self.task, using: .main) { task in
            MainActor.assumeIsolated { self.handleTask(task) }
        }
    }

    /// Asks iOS for a moment later on. It alone decides when that is.
    func schedule() {
        // What is planned is for the user's own library.
        guard !Demo.isOn else { return }
        guard (try? AppModel.shared?.core.shouldCheckInBackground()) ?? (AppSettings.shared.notifiesNewChapters || AppSettings.shared.showsBadge) else { return BGTaskScheduler.shared.cancel(taskRequestWithIdentifier: Self.task) }
        scheduleNextCheck()
    }
    /// The time before which iOS won't start the next check, unless it has passed.
    func nextCheck() async -> Date? {
        let id = Self.task
        let date: Date? = await withCheckedContinuation { result in
            // iOS calls this on a thread of its own.
            BGTaskScheduler.shared.getPendingTaskRequests { @Sendable requests in result.resume(returning: requests.first { $0.identifier == id }?.earliestBeginDate) }
        }
        return date.flatMap { $0 > .now ? $0 : nil }
    }
    private func scheduleNextCheck() {
        let request = BGAppRefreshTaskRequest(identifier: Self.task)
        request.earliestBeginDate = .now.addingTimeInterval(TimeInterval(max(AppSettings.shared.checkIntervalHours, 1)) * 3600)
        do {
            try BGTaskScheduler.shared.submit(request)
            writeLogDetail(option: .background, area: .notifications, message: "Asked iOS for a check in the background, not before \(request.earliestBeginDate?.ISO8601Format() ?? "now")", privateDetails: nil) // not translated
        } catch { Logbook.add(.warning, .notifications, "iOS allows no checks in the background: \(error.logText)") }
    }

    /// Asks the user when they never decided. Throws when the app may not send any.
    func requestPermission() async throws(CoreError) {
        let isAllowed: Bool
        do { isAllowed = try await center.requestAuthorization(options: [.alert, .sound, .badge]) } catch {
            throw .Internal(reason: T.notifications.theSystemDoesntLetThis)
        }
        Logbook.add(.normal, .notifications, "Notifications are \(isAllowed ? "allowed" : "not allowed")")
        guard isAllowed else { throw .Internal(reason: T.notifications.notificationsAreTurnedOffFor) }
    }

    /// Whether the user took it away in the system's settings.
    func isBlocked() async -> Bool { await center.notificationSettings().authorizationStatus == .denied }

    /// The number on the app's icon.
    // parity: notifications.badge
    func updateBadge(_ app: AppModel) {
        guard !Demo.isOn, let tracker = app.tracker else { return }
        let core = app.core
        Task.detached { try? await UNUserNotificationCenter.current().setBadgeCount(Int(core.unreadSeriesCount(tracker: tracker.id))) }
    }

    private func handleTask(_ task: BGTask) {
        let startedAt = Date.now
        Logbook.add(.normal, .notifications, "A check in the background begins")
        nonisolated(unsafe) let task = task
        let isCompleted = OSAllocatedUnfairLock(initialState: false)
        let complete: @Sendable (Bool) -> Void = { success in
            let isFirst = isCompleted.withLock { value in
                defer { value = true }
                return !value
            }
            if isFirst { task.setTaskCompleted(success: success) }
        }
        let work = Task {
            await checkForChapters()
            if !Task.isCancelled { Logbook.add(.normal, .notifications, "The check in the background is done after \(Int(-startedAt.timeIntervalSinceNow)) s") }
            complete(true)
        }
        // A request that is on its way can take longer than iOS waits, and then iOS would end the app.
        task.expirationHandler = { @Sendable in
            Logbook.add(.warning, .notifications, "iOS ended the check in the background after \(Int(-startedAt.timeIntervalSinceNow)) s")
            work.cancel()
            complete(false)
        }
    }

    private func checkForChapters() async {
        // iOS allows about half a minute, which may be too short for a migration. It runs when the user opens the app.
        guard OpenLibrary.shared.model != nil || !isMigrationPending(dataDir: Demo.folder.path) else { return scheduleNextCheck() }
        guard case .success(let app) = await OpenLibrary.shared.openLibrary() else { return }
        guard !Demo.isOn else { return }
        // The settings are only known now.
        schedule()
        guard app.core.logErrors({ try $0.shouldCheckInBackground() }) == true else { return }
        // parity: notifications.read
        let markReadAction = UNNotificationAction(identifier: Self.markReadActionId, title: T.chapters.markAsRead, options: .authenticationRequired)
        center.setNotificationCategories([UNNotificationCategory(identifier: Self.markReadActionId, actions: [markReadAction], intentIdentifiers: [])])
        for tracker in app.trackers where !Task.isCancelled {
            do {
                let news = try await app.core.fetchNewChapters(tracker: tracker.id, offsets: Dates.clock)
                // Those that wait come again, with what is new since.
                await dropPlanned(tracker.id)
                if let digest = news.digest {
                    try await send(digest, tracker.id, news.dueAt)
                } else if AppSettings.shared.notifiesNewChapters {
                    for new in news.chapters { try await send(new, tracker.id, news.dueAt) }
                }
                // Only now, as iOS can end this at any moment.
                if let dueAt = news.dueAt { try app.core.planNotifications(tracker: tracker.id, at: dueAt) } else { try app.core.markNewChaptersNotified(tracker: tracker.id) }
            } catch where Task.isCancelled {
                break
            } catch { Logbook.add(.problem, .notifications, "New chapters of \(tracker.id) couldn't be announced: \(error.logText)") }
            // iOS may have ended the check meanwhile. Nothing may begin then.
            guard !Task.isCancelled else { break }
            await app.downloads.runAutoDownloads(tracker.id)
        }
        updateBadge(app)
        await Widgets.update(app)
        guard !Task.isCancelled else { return }
        app.downloads.run("a check in the background")
        // As far as it gets. The rest waits until the app is opened, or for the next time.
        while app.downloads.isRunning, (try? await Task.sleep(for: .seconds(1))) != nil {}
    }

    /// What waits for its hour is nothing new for someone who opens the app before that.
    func dropPlanned(_ app: AppModel) async {
        guard !Demo.isOn else { return }
        for tracker in app.trackers { await dropPlanned(tracker.id) }
        app.core.logErrors { try $0.forgetPlannedNotifications() }
    }
    private func dropPlanned(_ tracker: String) async {
        center.removePendingNotificationRequests(withIdentifiers: await center.pendingNotificationRequests().map(\.identifier).filter { $0.hasPrefix("\(tracker) ") })
    }

    // parity: notifications.time
    private func add(_ content: UNNotificationContent, _ name: String, _ dueAt: Int64?) async throws {
        // iOS shows it then, whether or not the app may run.
        let trigger = dueAt.map { UNTimeIntervalNotificationTrigger(timeInterval: max(Date(timeIntervalSince1970: TimeInterval($0)).timeIntervalSinceNow, 1), repeats: false) }
        try await center.add(UNNotificationRequest(identifier: name, content: content, trigger: trigger))
    }
    private func send(_ digest: NewsDigest, _ tracker: String, _ dueAt: Int64?) async throws {
        let content = UNMutableNotificationContent()
        content.title = digest.title
        content.body = digest.text
        content.sound = .default
        content.threadIdentifier = "chapters"
        try await add(content, "\(tracker) digest", dueAt)
    }
    private func send(_ new: NewChapters, _ tracker: String, _ dueAt: Int64?) async throws {
        let content = UNMutableNotificationContent()
        content.title = new.title
        content.body = new.text
        content.sound = .default
        content.threadIdentifier = "chapters"
        content.userInfo = ["tracker": tracker, "series": new.item.id, "upTo": new.latestChapter ?? ""]
        if new.latestChapter != nil { content.categoryIdentifier = Self.markReadActionId }
        // parity: notifications.cover
        if let cover = await coverImage(new.cover) { content.attachments = [cover] }
        // A later one about the same series takes its place.
        try await add(content, "\(tracker) \(new.item.id)", dueAt)
    }

    /// iOS takes the file for itself.
    private func coverImage(_ cover: String?) async -> UNNotificationAttachment? {
        guard let url = cover.flatMap(URL.init(string:)), let data = try? await ImageLoader.shared.image(url, pixels: 400).jpegData(compressionQuality: 0.8) else { return nil }
        let file = FileManager.default.temporaryDirectory.appending(path: "\(UUID().uuidString).jpg")
        do {
            try data.write(to: file)
            return try UNNotificationAttachment(identifier: "cover", url: file)
        } catch { return nil }
    }

    func userNotificationCenter(_ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse) async {
        let info = response.notification.request.content.userInfo
        guard let tracker = info["tracker"] as? String, let series = info["series"] as? String else { return }
        guard !Demo.isOn else { return }
        // The tap may be what started the app.
        guard case .success(let app) = await OpenLibrary.shared.openLibrary() else { return }
        if response.actionIdentifier == UNNotificationDefaultActionIdentifier {
            await AppLock.shared.waitUntilUnlocked()
            if app.core.logErrors({ try $0.isSeriesLocked(tracker: tracker, series: series) }) != false, !(await AppLock.shared.authenticate(T.lock.unlock)) { return }
            return app.show(series, of: tracker)
        }
        guard response.actionIdentifier == Self.markReadActionId, let upTo = info["upTo"] as? String else { return }
        do { try await app.core.markNotifiedChaptersRead(tracker: tracker, series: series, upTo: upTo) } catch { Logbook.add(.warning, .notifications, "The tracker couldn't be told yet which chapters were read: \(error.logText)") }
        app.readElsewhere()
        updateBadge(app)
        await Widgets.update(app)
    }
    func userNotificationCenter(_ center: UNUserNotificationCenter, willPresent notification: UNNotification) async -> UNNotificationPresentationOptions { [.banner, .list] }
}
