import CryptoKit
import Foundation
import VendettaCore

/// The page cache on disk.
extension PageLoader {
    /// Downloaded pages have an absolute path instead of a name in the cache.
    nonisolated static func path(_ file: String) -> URL { file.hasPrefix("/") ? URL(filePath: file) : folder.appending(path: file) }

    /// The path for a copy without hidden parts. Downloaded pages aren't changed themselves.
    nonisolated static func erasedCopyPath(_ file: String, _ name: String) -> URL {
        let prefix = file.hasPrefix("/") ? SHA256.hash(data: Data(URL(filePath: file).pathComponents.suffix(4).joined(separator: "/").utf8)).map { String(format: "%02x", $0) }.joined() : file
        return folder.appending(path: "\(prefix)-\(name)")
    }

    @concurrent
    nonisolated static func write(_ data: Data, to path: URL) async throws {
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        try data.write(to: path, options: .atomic)
    }

    @concurrent
    nonisolated static func read(_ path: URL) async throws -> Data { try Data(contentsOf: path) }

    /// The size of the cache in bytes.
    @concurrent
    nonisolated static func cacheSize() async -> Int { files().reduce(0) { $0 + $1.size } }

    /// Marks files as just used, as `trim` deletes the oldest first.
    @concurrent
    nonisolated static func markAsUsed(_ files: [String]) async {
        for file in files { try? FileManager.default.setAttributes([.modificationDate: Date.now], ofItemAtPath: path(file).path) }
    }

    @concurrent
    nonisolated static func trim(to limit: Int) async {
        var files = files().sorted { $0.used > $1.used }
        var total = files.reduce(0) { $0 + $1.size }
        while total > limit, let last = files.popLast() {
            try? FileManager.default.removeItem(at: last.url)
            total -= last.size
        }
    }

    nonisolated static func files() -> [(url: URL, size: Int, used: Date)] {
        let keys: Set<URLResourceKey> = [.fileSizeKey, .contentModificationDateKey]
        let urls = (try? FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: Array(keys))) ?? []
        return urls.map { url in
            let values = try? url.resourceValues(forKeys: keys)
            return (url, values?.fileSize ?? 0, values?.contentModificationDate ?? .distantPast)
        }
    }
}
