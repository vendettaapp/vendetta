import CryptoKit
import Foundation
import VendettaCore

/// Pages on disk.
extension PageStore {
    /// Downloads are elsewhere and say where.
    nonisolated static func path(_ file: String) -> URL { file.hasPrefix("/") ? URL(filePath: file) : folder.appending(path: file) }

    @concurrent
    nonisolated static func write(_ data: Data, to path: URL) async throws {
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        try data.write(to: path, options: .atomic)
    }

    @concurrent
    nonisolated static func read(_ path: URL) async throws -> Data { try Data(contentsOf: path) }

    /// In bytes.
    @concurrent
    nonisolated static func kept() async -> Int { files().reduce(0) { $0 + $1.size } }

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

    /// Different for every version of every chapter.
    static func file(_ link: SourceLink, _ chapter: SourceChapter, page: Int, of count: Int) -> String {
        let place = link.place == .device ? "device" : "server"
        let parts = [place, link.source, link.manga, chapter.id, chapter.name, "\(chapter.releasedAt ?? 0)", "\(page)", "\(count)"]
        return SHA256.hash(data: Data(parts.joined(separator: "\n").utf8)).map { String(format: "%02x", $0) }.joined()
    }
}
