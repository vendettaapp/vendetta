import CoreImage
import CryptoKit
import ImageIO
import UIKit
import VendettaCore

/// Fetches pages, keeps them on disk, and draws them. What is being looked at goes first.
// parity: reader.loading
final class PageStore {
    nonisolated static let folder = URL.cachesDirectory.appending(path: "Pages")

    /// Told when a page turns out to have another size than before.
    var measured: ((ReaderPage) -> Void)?
    /// What pages look like that shouldn't show, and what to tell about each that is found.
    var hidden: [PageLook] = []
    var foundHidden: ((ReaderPage) -> Void)?
    private var isClosed = false
    /// Wanted by the overview, wherever the reader is.
    private var small: Set<String> = []
    private var downloads: [String: Task<Void, Error>] = [:]
    private var queue: [ReaderPage] = []
    private let pictures: NSCache<NSString, Picture> = {
        let cache = NSCache<NSString, Picture>()
        cache.totalCostLimit = 160 << 20
        return cache
    }()
    /// What there may be in `pictures` of each file.
    private var kept: [String: Set<String>] = [:]
    private var drawing: [String: Task<Picture, Error>] = [:]

    private static let session: URLSession = {
        let config = URLSessionConfiguration.ephemeral
        config.urlCache = nil
        // A server may first have to fetch the page from a slow site.
        config.timeoutIntervalForRequest = 90
        config.httpAdditionalHeaders = ["User-Agent": Device.userAgent]
        return URLSession(configuration: config)
    }()

    init() { try? FileManager.default.createDirectory(at: Self.folder, withIntermediateDirectories: true) }

    private func key(_ page: ReaderPage, _ treatment: Treatment) -> String { "\(page.file) \(treatment.name)" }
    func isKept(_ page: ReaderPage) -> Bool { FileManager.default.fileExists(atPath: Self.path(page.file).path) }

    func ready(_ page: ReaderPage, _ treatment: Treatment) -> Picture? {
        let picture = pictures.object(forKey: key(page, treatment) as NSString)
        if let picture { measure(page, picture) }
        return picture
    }
    private func measure(_ page: ReaderPage, _ picture: Picture) { measure(page, picture.page) }
    private func measure(_ page: ReaderPage, _ size: CGSize) {
        let shape = page.shape
        page.size = size
        if let shape, abs(shape - size.height / max(size.width, 1)) < 0.002 { return }
        measured?(page)
    }
    /// Knowing how tall pages are before they come into view keeps strips from growing under the finger.
    private func measure(_ page: ReaderPage) async {
        if page.size == nil, let size = await Self.size(Self.path(page.file)), page.size == nil { measure(page, size) }
    }

    /// Before it is drawn, so that a page that is loaded ahead is gone before anyone sees it.
    func check(_ page: ReaderPage) async {
        guard !hidden.isEmpty, !page.isChecked, isKept(page) else { return }
        page.isChecked = true
        guard let look = await Self.look(Self.path(page.file)), isHiddenPage(look: look, hidden: hidden) else { return }
        foundHidden?(page)
    }
    /// Another one was hidden, so the pages that are here may look like it.
    func hide(_ look: PageLook, among pages: [ReaderPage]) {
        hidden.append(look)
        for page in pages {
            page.isChecked = false
            if isKept(page) { Task { await check(page) } }
        }
    }
    func look(_ page: ReaderPage) async throws -> PageLook? {
        try await fetch(page)
        return await Self.look(Self.path(page.file))
    }

    func picture(_ page: ReaderPage, _ treatment: Treatment) async throws -> Picture {
        if let ready = ready(page, treatment) { return ready }
        try await fetch(page)
        let key = key(page, treatment)
        let limit = treatment.fullSize ? nil : Self.widest
        let task = drawing[key] ?? Task { try await Self.draw(Self.path(page.file), treatment, widest: limit) }
        drawing[key] = task
        defer { if drawing[key] == task { drawing[key] = nil } }
        do {
            let picture = try await task.value
            // The page was let go of meanwhile, to load it again.
            if task.isCancelled { throw CancellationError() }
            pictures.setObject(picture, forKey: key as NSString, cost: picture.bytes)
            kept[page.file, default: []].insert(key)
            measure(page, picture)
            return picture
        } catch {
            // Whatever was sent isn't a picture, so the next attempt has to ask again.
            if !(error is CancellationError), page.url != nil { try? FileManager.default.removeItem(at: Self.path(page.file)) }
            throw error
        }
    }

    /// As the source sent it.
    func original(_ page: ReaderPage) async throws -> Data {
        try await fetch(page)
        return try await Self.read(Self.path(page.file))
    }

    /// A page as a cover: no larger than one has to be, and of a strip only a piece. `middle` is where, from 0 to 1.
    func cover(_ page: ReaderPage, middle: Double) async throws -> Data {
        try await fetch(page)
        return try await Self.cover(Self.path(page.file), middle)
    }

    /// What is on screen of a page, as sharp as it is. Of a long one only a piece, because text isn't found in one that is too long.
    func piece(_ page: ReaderPage, middle: Double) async throws -> UIImage {
        try await fetch(page)
        return try await Self.piece(Self.path(page.file), middle)
    }

    func thumbnail(_ page: ReaderPage, pixels: Int) async throws -> UIImage {
        small.insert(page.file)
        defer { small.remove(page.file) }
        // Pages to read go first.
        while !isKept(page), downloads.count >= 4 { try await Task.sleep(for: .seconds(0.15)) }
        try await fetch(page)
        return try await Self.shrink(Self.path(page.file), pixels)
    }

    /// Loads these and nothing else, first ones first.
    func want(_ pages: [ReaderPage]) {
        let files = Set(pages.map(\.file))
        for (file, task) in downloads where !files.contains(file) && !small.contains(file) {
            task.cancel()
            downloads[file] = nil
        }
        queue = []
        for page in pages where downloads[page.file] == nil {
            if !isKept(page) { queue.append(page) } else {
                if page.size == nil { Task { await measure(page) } }
                if !page.isChecked, !hidden.isEmpty { Task { await check(page) } }
            }
        }
        next()
    }

    func forget(_ page: ReaderPage) {
        downloads[page.file]?.cancel()
        downloads[page.file] = nil
        for (key, task) in drawing where key.hasPrefix("\(page.file) ") {
            task.cancel()
            drawing[key] = nil
        }
        (page.size, page.isLoaded, page.progress) = (nil, false, 0)
        if page.url != nil { try? FileManager.default.removeItem(at: Self.path(page.file)) }
        kept.removeValue(forKey: page.file)?.forEach { pictures.removeObject(forKey: $0 as NSString) }
    }

    func stop() {
        queue = []
        downloads.values.forEach { $0.cancel() }
        downloads = [:]
    }

    /// For good, unlike `stop`.
    func close() {
        isClosed = true
        stop()
    }

    private func next() {
        while downloads.count < 4, !queue.isEmpty {
            let page = queue.removeFirst()
            if downloads[page.file] == nil, !isKept(page) { start(page) }
        }
    }
    @discardableResult
    private func start(_ page: ReaderPage) -> Task<Void, Error> {
        let task = download(page)
        downloads[page.file] = task
        // Makes room for the next one, whether anyone waits for this one or not.
        Task {
            _ = await task.result
            if downloads[page.file] == task {
                downloads[page.file] = nil
                next()
            }
        }
        return task
    }

    private func fetch(_ page: ReaderPage) async throws {
        if isKept(page) { return }
        if isClosed { throw CancellationError() }
        try await (downloads[page.file] ?? start(page)).value
    }

    private func download(_ page: ReaderPage) -> Task<Void, Error> {
        Task {
            guard let url = page.url else { throw URLError(.badURL) }
            let body: Data
            if url.scheme == ExtensionImage.scheme {
                body = try await ExtensionImage.load(url)
            } else {
                page.progress = 0
                let (data, response) = try await Self.session.checked(URLRequest(url: url)) { part in
                    // Pieces come far more often than a ring could show.
                    Task { @MainActor in if part - page.progress > 0.02 || part == 1 { page.progress = part } }
                }
                guard response.statusCode == 200 else { throw CoreError.Http(status: UInt16(clamping: response.statusCode)) }
                body = data
            }
            try Task.checkCancellation()
            try await Self.write(body, to: Self.path(page.file))
            await check(page)
            await measure(page)
        }
    }
}
