import SwiftUI
import VendettaCore

/// A row of what a tracker listed. Such entries have no ids, and by their place alone, what was opened in one would stay open
/// in whatever takes that place when the list is sorted differently.
struct KeyedRow<Value>: Identifiable {
    let id: String
    let index: Int
    let value: Value
}

extension Array {
    /// Named after what tells them apart. Those that are the same are counted.
    func withStableKeys(_ parts: (Element) -> [String?]) -> [KeyedRow<Element>] {
        var known: [String: Int] = [:]
        return enumerated().map { index, value in
            let name = parts(value).map { $0 ?? "" }.joined(separator: "\n")
            known[name, default: 0] += 1
            return KeyedRow(id: "\(known[name]!) \(name)", index: index, value: value)
        }
    }
}

extension Comment {
    var name: [String?] { [author, createdAt, String(text.prefix(60))] }
}
extension VendettaCore.Collection {
    var name: [String?] { [title, author, createdAt] }
}
