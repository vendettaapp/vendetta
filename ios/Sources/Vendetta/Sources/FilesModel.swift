import Foundation
import Observation
import VendettaCore

/// Comics that the reader has as files. Adding goes on when its screen is closed.
@Observable
final class FilesModel {
    private let core: Vendetta
    private(set) var all: [OwnFiles]
    private(set) var progress: Progress?
    var report: Report?

    struct Progress: Equatable { let number, total: Int }
    struct Report { let title, text: String }

    private nonisolated struct Picked: Sendable {
        let url: URL
        var folders: [String] = []
        let isOurs: Bool
    }

    init(core: Vendetta) {
        self.core = core
        all = (try? core.ownFiles()) ?? []
    }

    /// Copies, as the picker gives them.
    func add(_ files: [URL]) {
        work { files.map { Picked(url: $0, isOurs: true) } }
    }
    /// All that is in it, however deep.
    func add(folder: URL) {
        let isScoped = folder.startAccessingSecurityScopedResource()
        work { Self.comics(in: folder) } done: {
            if isScoped { folder.stopAccessingSecurityScopedResource() }
        }
    }
    func rename(_ series: OwnFiles, to title: String) throws {
        try core.renameOwnFiles(id: series.id, title: title)
        reload()
    }
    /// All of the series without chapters.
    func remove(_ series: OwnFiles, chapters: [String] = []) throws {
        try core.removeOwnFiles(id: series.id, chapters: chapters)
        reload()
    }

    private func reload() { all = (try? core.ownFiles()) ?? [] }

    private func work(_ find: @escaping @Sendable () -> [Picked], done: @escaping () -> Void = {}) {
        guard progress == nil else { return done() }
        progress = Progress(number: 0, total: 0)
        Task {
            let files = (try? await core.away { _ in find() }) ?? []
            var (added, failures) = (0, [String]())
            for (index, file) in files.enumerated() {
                progress = Progress(number: index + 1, total: files.count)
                do {
                    added += Int(try await core.away { try Self.add(file, to: $0) })
                    if added > 0 { reload() }
                } catch { failures.append("\(file.url.lastPathComponent): \(error.core.detail)") }
            }
            done()
            progress = nil
            report = Self.report(files.count, added, failures)
        }
    }

    private static func report(_ files: Int, _ added: Int, _ failures: [String]) -> Report {
        if files == 0 { return Report(title: T.files.nothingFound, text: "") }
        let title = added > 0 ? T.files.added(added) : failures.isEmpty ? T.files.nothingNew : T.files.notAdded(failures.count)
        // More than a few say nothing new.
        let some = failures.prefix(5) + (failures.count > 5 ? ["…"] : [])
        return Report(title: title, text: ((added > 0 && !failures.isEmpty ? [T.files.notAdded(failures.count)] : []) + some).joined(separator: "\n"))
    }

    private nonisolated static func add(_ file: Picked, to core: Vendetta) throws -> UInt32 {
        func add(_ url: URL) throws -> UInt32 {
            try core.addFile(file: PickedFile(path: url.path(percentEncoded: false), name: file.url.lastPathComponent, folders: file.folders, isOurs: file.isOurs))
        }
        if file.isOurs {
            defer { try? FileManager.default.removeItem(at: file.url) }
            return try add(file.url)
        }
        // Those in iCloud may have to be fetched first.
        var (failure, result): (NSError?, Result<UInt32, Error>?)
        NSFileCoordinator().coordinate(readingItemAt: file.url, error: &failure) { url in result = Result { try add(url) } }
        if let failure { throw failure }
        return try result?.get() ?? 0
    }
    private nonisolated static func comics(in folder: URL) -> [Picked] {
        let found = FileManager.default.enumerator(at: folder, includingPropertiesForKeys: nil, options: .skipsHiddenFiles)?.compactMap { $0 as? URL } ?? []
        let start = folder.standardizedFileURL.pathComponents.count - 1
        return found.filter { ["cbz", "zip"].contains($0.pathExtension.lowercased()) }
            .map { Picked(url: $0, folders: Array($0.standardizedFileURL.pathComponents.dropFirst(start).dropLast()), isOurs: false) }
            .sorted { $0.url.path().localizedStandardCompare($1.url.path()) == .orderedAscending }
    }
}
