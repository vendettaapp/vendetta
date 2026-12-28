import Foundation
import os
import VendettaCore
#if canImport(JavaBridge)
import JavaBridge

/// Runs Mihon extensions in the Java that comes with the app. It starts with the first request and stays until the app ends.
nonisolated final class ExtensionHost: ExtensionRuntime {
    static let shared: ExtensionRuntime? = ExtensionHost()

    private let started = Task<Void, Error>.RetryableTask { try await ExtensionHost.start() }
    /// Requests mostly wait for websites, so many run side by side. Each holds a thread here and one in Java, so not without end.
    private static let requestQueue: OperationQueue = {
        let queue = OperationQueue()
        queue.maxConcurrentOperationCount = 24
        queue.qualityOfService = .userInitiated
        return queue
    }()
    /// Not in line with the requests, which may be waiting for one of these.
    private static let eventQueue = DispatchQueue(label: "extensions", qos: .userInitiated, attributes: .concurrent)

    func call(request: String, isAwaited: Bool) async throws -> Data {
        try await started.value
        let sent = Date.now
        do { return try await run(request) } catch CoreError.Challenge(let address) {
            guard let url = URL(string: address), await SiteCheck.shared.solve(url, requestedAt: sent, canPrompt: isAwaited) else {
                throw CoreError.Challenge(url: address)
            }
            do { return try await run(request) } catch CoreError.Challenge(let address) {
                await SiteCheck.shared.decline(URL(string: address))
                throw CoreError.Challenge(url: address)
            }
        }
    }

    private func run(_ request: String) async throws -> Data {
        // Pictures that were scrolled past aren't needed any more.
        let isOver = OSAllocatedUnfairLock(initialState: false)
        return try await withTaskCancellationHandler {
            try await withCheckedThrowingContinuation { continuation in
                Self.requestQueue.addOperation {
                    continuation.resume(with: Result { if isOver.withLock({ $0 }) { throw CoreError.Cancelled } else { try Self.callJava(request) } })
                }
            }
        } onCancel: { isOver.withLock { $0 = true } }
    }

    /// Something that happened in one of the extensions' web pages.
    static func sendEvent(_ message: String) async -> Data? {
        await withCheckedContinuation { continuation in
            eventQueue.async { continuation.resume(returning: try? callJava(message)) }
        }
    }

    /// Tries the parts that only work on a phone. Start the app with VENDETTA_CHECK set, see runtime/README.md.
    static func runSelfTest() {
        guard ProcessInfo.processInfo.environment["VENDETTA_CHECK"] != nil else { return }
        Task {
            let result = try? await shared?.call(request: #"{"do":"check"}"#, isAwaited: true)
            print("CHECK", result.map { String(decoding: $0, as: UTF8.self) } ?? "FAILED: no answer")
            print("CHECK DONE")
        }
    }

    private static func callJava(_ request: String) throws -> Data {
        var length = 0
        var failed = false
        guard let bytes = java_call(request, Clearance.encodedForExtensions(), &length, &failed) else {
            throw CoreError.Internal(reason: T.sources.thePartThatRunsSources)
        }
        let answer = Data(bytesNoCopy: bytes, count: length, deallocator: .free)
        if !failed { return answer }
        throw parseSourceError(written: String(decoding: answer, as: UTF8.self), offline: Connection.isOffline)
    }

    private static func start() async throws {
        guard let framework = Bundle.main.privateFrameworksURL?.appending(path: "OpenJDKRuntime.framework") else {
            throw CoreError.Internal(reason: T.sources.theAppIsIncomplete)
        }
        let folder = URL.applicationSupportDirectory.appending(path: "Vendetta/extension-data")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let home = framework.appending(path: "lib").path
        let jars = framework.appending(path: "host").path
        let selfTest = Bundle.main.path(forResource: "check", ofType: "jar").map { ":" + $0 } ?? ""
        let options = [
            // The host replaces some classes of its libraries, so it goes first.
            "-Djava.class.path=\(jars)/host.jar:\(jars)/libraries.jar\(selfTest)",
            "-Xbootclasspath/a:\(jars)/logging.jar",
            "-Djava.home=\(home)",
            "-Djava.io.tmpdir=\(NSTemporaryDirectory())",
            "-Duser.home=\(folder.path)",
            "-Djavax.net.ssl.trustStore=\(home)/lib/security/cacerts",
            "-Djavax.net.ssl.trustStorePassword=changeit",
            "-Djava.awt.headless=true",
            "-Dfile.encoding=UTF-8",
            "-Dhttp.agent=\(await SiteCheckPage.userAgent() ?? Device.userAgent)",
            "-Dorg.slf4j.simpleLogger.defaultLogLevel=warn",
            "-XX:+UseSerialGC", "-Xss8m", "-Xms32m", "-Xmx640m",
        ]
        java_listen { message in
            guard let message else { return }
            let data = Data(bytes: message, count: strlen(message))
            DispatchQueue.main.async { SourceWebPages.shared.handle(data) }
        }
        let failure: String? = await withCheckedContinuation { continuation in
            let thread = Thread {
                var list = options.map { UnsafePointer(strdup($0)) }
                let message = java_start(&list, Int32(list.count), folder.path)
                list.forEach { free(UnsafeMutablePointer(mutating: $0)) }
                continuation.resume(returning: message.map { String(cString: $0) })
                free(message)
            }
            thread.stackSize = 8 << 20
            thread.start()
        }
        if let failure { throw CoreError.Internal(reason: T.sources.didntStart(reason: failure)) }
        // It starts without any, and the user shouldn't have to sign in every day.
        await WebsiteCookies.sendToExtensions()
    }
}

private extension Task where Failure == Error {
    /// Begins when it's first needed, and again when it failed.
    nonisolated final class RetryableTask: Sendable {
        private let task = OSAllocatedUnfairLock<Task?>(initialState: nil)
        private let work: @Sendable () async throws -> Success

        init(_ work: @escaping @Sendable () async throws -> Success) { self.work = work }

        var value: Success {
            get async throws {
                let running = task.withLock { task in
                    let running = task ?? Task { [work] in try await work() }
                    task = running
                    return running
                }
                do { return try await running.value } catch {
                    task.withLock { if $0 == running { $0 = nil } }
                    throw error
                }
            }
        }
    }
}
#else
enum ExtensionHost {
    static let shared: ExtensionRuntime? = nil
    static func runSelfTest() {}
}
#endif
