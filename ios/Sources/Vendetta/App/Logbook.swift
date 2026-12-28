import Foundation
import MetricKit
import OSLog
import SwiftUI
import UserNotifications
import VendettaCore

/// What the app did. The core writes it to a file, so that it is still there after a crash.
// parity: settings.log
nonisolated enum Logbook {
    private static let logger = Logger(subsystem: "party.cleo.vendetta", category: "core")
    private static let reports = CrashReporter()

    /// `message` is in English. The core removes private data from it, but titles only if `markTitle` was used.
    static func add(_ level: LogLevel, _ area: LogArea, _ message: String) {
        if level != .detail { logger.log(level: level == .problem ? .error : .default, "\(systemLogText(message: message), privacy: .private)") }
        writeLog(level: level, area: area, message: message)
    }

    /// Has to come before anything can go wrong.
    @MainActor static func start() {
        var name = utsname()
        uname(&name)
        let device = withUnsafeBytes(of: &name.machine) { String(decoding: $0.prefix { $0 != 0 }, as: UTF8.self) }
        startLog(folder: URL.applicationSupportDirectory.appending(path: "Log").path,
                 about: "Vendetta \(Device.version) on \(UIDevice.current.systemName) \(UIDevice.current.systemVersion), \(device)")
        NSSetUncaughtExceptionHandler(crashed)
        // iOS says here at the next start how the app ended.
        MXMetricManager.shared.add(reports)
        for (event, isInFront) in [(UIApplication.didBecomeActiveNotification, true), (UIApplication.didEnterBackgroundNotification, false)] {
            NotificationCenter.default.addObserver(forName: event, object: nil, queue: .main) { _ in setAppInForeground(now: isInFront) }
        }
        NotificationCenter.default.addObserver(forName: UIApplication.didReceiveMemoryWarningNotification, object: nil, queue: .main) { _ in
            add(.warning, .app, "iOS says that memory is running out, \(os_proc_available_memory() / 1_000_000) MB are left")
        }
        NotificationCenter.default.addObserver(forName: UIApplication.willTerminateNotification, object: nil, queue: .main) { _ in
            add(.normal, .app, "The app is closed")
            // The user or iOS closed it, so it didn't crash.
            setAppInForeground(now: false)
        }
    }

    /// On whichever thread it happened.
    private static let crashed: @convention(c) (NSException) -> Void = { error in
        logCrash(message: "The app crashed: \(error)\n" + error.callStackSymbols.prefix(40).joined(separator: "\n")) // not translated
    }

    nonisolated private final class CrashReporter: NSObject, MXMetricManagerSubscriber, Sendable {
        func didReceive(_ payloads: [MXDiagnosticPayload]) {
            for payload in payloads {
                for crash in payload.crashDiagnostics ?? [] {
                    let why = [crash.terminationReason, crash.exceptionReason?.composedMessage, crash.signal.map { "signal \($0)" }, crash.exceptionType.map { "exception \($0)" }]
                    Logbook.add(.problem, .app, "iOS reports a crash before \(payload.timeStampEnd.ISO8601Format()): \(why.compactMap(\.self).joined(separator: ", "))\n\(Logbook.stackFrames(crash.callStackTree))") // not translated
                }
                for hang in payload.hangDiagnostics ?? [] {
                    Logbook.add(.problem, .app, "iOS reports that the app didn't answer for \(hang.hangDuration) before \(payload.timeStampEnd.ISO8601Format())\n\(Logbook.stackFrames(hang.callStackTree))") // not translated
                }
            }
        }
    }

    /// Where the thread was that it happened on, from the inside out. The rest is about threads that waited.
    private static func stackFrames(_ tree: MXCallStackTree) -> String {
        struct Tree: Decodable { let callStacks: [Stack] }
        struct Stack: Decodable { let threadAttributed: Bool?; let callStackRootFrames: [Frame] }
        struct Frame: Decodable { let binaryName: String?; let offsetIntoBinaryTextSegment: Int?; let subFrames: [Frame]? }
        guard let tree = try? JSONDecoder().decode(Tree.self, from: tree.jsonRepresentation()) else { return "" }
        let stack = tree.callStacks.first { $0.threadAttributed == true } ?? tree.callStacks.first
        var (stackFrames, next) = ([String](), stack?.callStackRootFrames.first)
        while let frame = next, stackFrames.count < 40 {
            stackFrames.append("\(frame.binaryName ?? "?") + \(frame.offsetIntoBinaryTextSegment ?? 0)")
            next = frame.subFrames?.first
        }
        return stackFrames.joined(separator: "\n")
    }

    /// What only the app knows about the device. None of it says who the user is.
    @MainActor static func deviceFacts() async -> [String] {
        let notifications = switch await UNUserNotificationCenter.current().notificationSettings().authorizationStatus {
        case .authorized: "allowed"
        case .denied: "denied"
        case .notDetermined: "not asked yet"
        case .provisional, .ephemeral: "allowed without sound"
        @unknown default: "unknown"
        }
        let background = switch UIApplication.shared.backgroundRefreshStatus {
        case .available: "allowed"
        case .denied: "turned off by the user"
        case .restricted: "restricted"
        @unknown default: "unknown"
        }
        let isTestFlight = Bundle.main.appStoreReceiptURL?.lastPathComponent == "sandboxReceipt" // not translated
        let signing = SigningExpiry.expiresAt.map { "signed by a tool until \($0.ISO8601Format())" } ?? (isTestFlight ? "TestFlight" : "without a signing profile")
        return [
            "Time zone: \(TimeZone.current.identifier.isEmpty ? "unknown" : "UTC\(TimeZone.current.secondsFromGMT() >= 0 ? "+" : "")\(Double(TimeZone.current.secondsFromGMT()) / 3600)")",
            "Installed: \(signing), \(Bundle.main.bundleIdentifier == "party.cleo.vendetta" ? "own app ID" : "another app ID")",
            "Notifications: \(notifications). Background refresh: \(background). Low Power Mode: \(ProcessInfo.processInfo.isLowPowerModeEnabled ? "on" : "off")",
            "Storage free: \(Device.freeSpace.map { "\($0 / 1_000_000_000) GB" } ?? "unknown")",
        ]
    }
    @MainActor private static func facts() async -> [String] {
        let library = if let core = AppModel.shared?.core { (try? await core.runInBackground { $0.logFacts() }) ?? [] } else { ["The library isn't open"] }
        return await deviceFacts() + library
    }

    /// The log as a file. Works without a library as well.
    @MainActor static func file(_ sharing: LogSharing) async -> URL? {
        await write(sharing, facts())
    }
    @concurrent
    private static func write(_ sharing: LogSharing, _ facts: [String]) async -> URL? {
        let file = URL.temporaryDirectory.appending(path: "Vendetta log.txt")
        do { try exportLog(sharing: sharing, facts: facts).write(to: file, atomically: true, encoding: .utf8) } catch { return nil }
        return file
    }
    /// The newest part of it, to paste into a report.
    @MainActor static func shortText() async -> String {
        let facts = await facts()
        return await Task.detached { shortLog(facts: facts) }.value
    }
}

nonisolated extension Error {
    /// For the log, in English. What iOS says about files has their names in it, so of its own errors only the number is used.
    var logText: String {
        if let error = self as? CoreError { return describeError(error: error).logText }
        let error = self as NSError
        let cause = (error.userInfo[NSUnderlyingErrorKey] as? NSError).map { ", because of \($0.domain) \($0.code)" } ?? ""
        return "\(error.domain) \(error.code)\(cause)"
    }
}
