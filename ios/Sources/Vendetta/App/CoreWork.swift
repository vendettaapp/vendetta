import Foundation
import VendettaCore

// Everything the core does without waiting for a website, it does at once, on the thread that asks. That is right for small answers.
// What goes through a whole library, a history or all chapters of a series belongs into `runInBackground`.

nonisolated extension CoreError {
    func log() {
        if self != .Cancelled { Logbook.add(.warning, .app, "Something didn't work: \(logText)") }
    }
}

extension Vendetta {
    /// For an action of the user. An error is logged and shown in an alert.
    @MainActor @discardableResult
    func showErrors<Value>(_ work: (Vendetta) throws -> Value) -> Value? {
        do { return try work(self) } catch {
            error.core.tell()
            return nil
        }
    }

    /// For what a screen loads by itself. An error is only logged, because the user didn't ask for anything.
    @discardableResult
    nonisolated func logErrors<Value>(_ work: (Vendetta) throws -> Value?) -> Value? {
        do { return try work(self) } catch {
            error.core.log()
            return nil
        }
    }

    /// Runs core work off the main thread, for what takes long enough to stop a scroll.
    @concurrent
    nonisolated func runInBackground<Value: Sendable>(_ work: @Sendable (Vendetta) throws -> Value) async throws -> Value { try work(self) }
}
