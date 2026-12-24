import Foundation
import VendettaCore

/// The last answer of the core, asked again only when what it depends on changes. Drawing twice doesn't ask twice.
final class Remembered<Key: Equatable, Value> {
    private var last: (key: Key, value: Value)?

    func value(for key: Key, _ make: () -> Value) -> Value {
        if let last, last.key == key { return last.value }
        let value = make()
        last = (key, value)
        return value
    }
}
