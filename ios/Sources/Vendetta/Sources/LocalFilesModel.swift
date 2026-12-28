import Foundation
import Observation
import VendettaCore

/// Comics that the user has as files. Adding goes on when its screen is closed.
@Observable
final class LocalFilesModel {
    private let core: Vendetta
    private(set) var all: [LocalFileSeries]
    private(set) var progress: Progress?
    var report: Report?

    struct Progress: Equatable { let number, total: Int }
    struct Report {
        let title, text: String
        /// Where all of it is, if that is one place.
        var series: String?
    }

    private nonisolated struct PickedItem: Sendable {
        let url: URL
        var folders: [String] = []
        let isTemporaryCopy: Bool
    }

    /// From another app, while others were still being added.
    @ObservationIgnored private var queuedFiles: [URL] = []

    init(core: Vendetta) {
        self.core = core
        all = core.logErrors { try $0.localFiles() } ?? []
    }

    /// Copies, as the picker and other apps give them.
    func add(_ files: [URL]) {
        guard progress == nil else { return queuedFiles += files }
        importFiles { files.map { PickedItem(url: $0, isTemporaryCopy: true) } }
    }
    /// All that is in it, however deep.
    func add(folder: URL) {
        let isScoped = folder.startAccessingSecurityScopedResource()
        importFiles { Self.findComics(in: folder) } done: {
            if isScoped { folder.stopAccessingSecurityScopedResource() }
        }
    }
    func rename(_ series: LocalFileSeries, to title: String) throws {
        try core.renameLocalSeries(id: series.id, title: title)
        reload()
    }
    /// All of the series without chapters.
    func remove(_ series: LocalFileSeries, chapters: [String] = []) throws {
        try core.removeLocalFiles(id: series.id, chapters: chapters)
        reload()
    }

    private func reload() { all = core.logErrors { try $0.localFiles() } ?? [] }

    private func importFiles(_ find: @escaping @Sendable () -> [PickedItem], done: @escaping () -> Void = {}) {
        guard progress == nil else { return done() }
        progress = Progress(number: 0, total: 0)
        Task {
            let files = (try? await core.runInBackground { _ in find() }) ?? []
            var (added, series, failures) = (0, Set<String>(), [String]())
            for (index, file) in files.enumerated() {
                progress = Progress(number: index + 1, total: files.count)
                do {
                    let new = try await core.runInBackground { try Self.add(file, to: $0) }
                    added += Int(new.addedChapterCount)
                    series.formUnion(new.seriesIds)
                    if added > 0 { reload() }
                } catch { failures.append("\(file.url.lastPathComponent): \(error.core.short)") }
            }
            done()
            progress = nil
            report = Self.report(files.count, added, failures)
            if series.count == 1 { report?.series = series.first }
            if !queuedFiles.isEmpty {
                let files = queuedFiles
                queuedFiles = []
                add(files)
            }
        }
    }

    private static func report(_ files: Int, _ added: Int, _ failures: [String]) -> Report {
        if files == 0 { return Report(title: T.files.nothingFound, text: "") }
        let title = added > 0 ? T.files.added(added) : failures.isEmpty ? T.files.nothingNew : T.files.notAdded(failures.count)
        // More than a few say nothing new.
        let some = failures.prefix(5) + (failures.count > 5 ? ["…"] : [])
        return Report(title: title, text: ((added > 0 && !failures.isEmpty ? [T.files.notAdded(failures.count)] : []) + some).joined(separator: "\n"))
    }

    private nonisolated static func add(_ file: PickedItem, to core: Vendetta) throws -> AddFileResult {
        func add(_ url: URL) throws -> AddFileResult {
            let path = url.path(percentEncoded: false)
            guard isPdfFile(path: path) else { return try core.addFile(file: PickedFile(path: path, name: file.url.lastPathComponent, folders: file.folders, isTemporaryCopy: file.isTemporaryCopy)) }
            let pages = try PdfPages.draw(url)
            defer { try? FileManager.default.removeItem(at: pages) }
            return try core.addFile(file: PickedFile(path: pages.path(percentEncoded: false), name: file.url.lastPathComponent, folders: file.folders, isTemporaryCopy: true))
        }
        if file.isTemporaryCopy {
            defer { try? FileManager.default.removeItem(at: file.url) }
            return try add(file.url)
        }
        // Those in iCloud may have to be fetched first.
        var (failure, result): (NSError?, Result<AddFileResult, Error>?)
        NSFileCoordinator().coordinate(readingItemAt: file.url, error: &failure) { url in result = Result { try add(url) } }
        if let failure { throw failure }
        return try result?.get() ?? AddFileResult(addedChapterCount: 0, seriesIds: [])
    }
    /// What the core finds worth adding, however deep.
    private nonisolated static func findComics(in folder: URL, _ folders: [String] = []) -> [PickedItem] {
        let all = (try? FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: [.isDirectoryKey], options: .skipsHiddenFiles)) ?? []
        let isFolder = { (url: URL) in (try? url.resourceValues(forKeys: [.isDirectoryKey]).isDirectory) == true }
        let files = Dictionary(all.filter { !isFolder($0) }.map { ($0.lastPathComponent, $0) }, uniquingKeysWith: { first, _ in first })
        let (contents, inner) = (folderContents(names: Array(files.keys)), folders + [folder.lastPathComponent])
        return (contents.isChapter ? [PickedItem(url: folder, folders: folders, isTemporaryCopy: false)] : [])
            + contents.files.compactMap { files[$0] }.map { PickedItem(url: $0, folders: inner, isTemporaryCopy: false) }
            + all.filter(isFolder).sorted { $0.lastPathComponent.localizedStandardCompare($1.lastPathComponent) == .orderedAscending }.flatMap { findComics(in: $0, inner) }
    }
}
