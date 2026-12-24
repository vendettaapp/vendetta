import Foundation
import VendettaCore

// Everything the core does without waiting for a website, it does at once, on the thread that asks. That is right for small answers.

extension Vendetta {
    /// For what the reader asked for. When it doesn't work, they hear about it.
    @MainActor @discardableResult
    func attempt<Value>(_ work: (Vendetta) throws -> Value) -> Value? {
        do { return try work(self) } catch {
            error.core.tell()
            return nil
        }
    }

    /// For what takes long enough to stop a scroll, such as whole files.
    @concurrent
    nonisolated func away<Value: Sendable>(_ work: @Sendable (Vendetta) throws -> Value) async throws -> Value { try work(self) }
}
