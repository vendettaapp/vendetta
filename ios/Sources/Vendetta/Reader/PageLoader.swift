import CoreImage
import CryptoKit
import ImageIO
import UIKit
import VendettaCore

/// Downloads, caches and decodes pages. Visible pages come first.
// parity: reader.loading
final class PageLoader {
    nonisolated static let folder = URL.cachesDirectory.appending(path: "Pages")

    /// Called when the height ratio of a page changes.
    var onSizeChanged: ((ReaderPage) -> Void)?
    /// Pages with a height ratio below this are checked for a drawing across both halves.
    var spreadDetectionRatio: Double?
    /// Called when hidden parts were erased from a page, or restored.
    var onErased: ((ReaderPage) -> Void)?
    /// Called when a hidden part is cut off at the edge of a page. Returns the neighboring page if it has to be checked again.
    var onPartialMatch: ((ReaderPage, PartialMatch) -> ReaderPage?)?
    /// Finds the hidden parts on pages. Nil if nothing is hidden.
    private var eraser: Task<PageEraser?, Never>?
    /// Counts the changes of `eraser`.
    private var eraserRevision = 0
    private var eraseTasks: [String: Task<Void, Never>] = [:]
    private var eraseAllTask: Task<Void, Never>?
    /// Pages that show their hidden parts until these are inpainted.
    private var pendingInpaints: [(page: ReaderPage, erased: ErasedPage, revision: Int)] = []
    private var inpaintTask: Task<Void, Never>?
    /// In the order in which they are read.
    private var pagesToLoad: [ReaderPage] = []
    /// Pages whose download failed, until the next attempt.
    private var failedPages: [String: FailedPage] = [:]
    private struct FailedPage {
        let page: ReaderPage
        let error: CoreError
        let retryTask: Task<Void, Never>
    }
    private let retryTracker = PageRetryTracker()
    /// Called when the image URLs of this chapter have expired.
    var onUrlsExpired: ((String) -> Void)?
    private var isClosed = false
    /// Pages whose thumbnails are visible. Their downloads continue even if the pages aren't in `pagesToLoad`.
    private var thumbnailRequests: Set<String> = []
    private var downloads: [String: Task<Void, Error>] = [:]
    private var queue: [ReaderPage] = []
    /// Counts the calls of `load`.
    private var loadRevision = 0
    /// Pages to decode before they are visible.
    private var pagesToDecode: (pages: [ReaderPage], options: RenderOptions) = ([], RenderOptions())
    private var decodeAheadTasks: [String: Task<Void, Never>] = [:]
    private let decodedPages: NSCache<NSString, DecodedPage> = {
        let cache = NSCache<NSString, DecodedPage>()
        cache.totalCostLimit = (isLowMemoryDevice ? 96 : 160) << 20
        return cache
    }()
    /// The keys in `decodedPages` for each file.
    private var cachedKeys: [String: Set<String>] = [:]
    private var decodeTasks: [String: Task<DecodedPage, Error>] = [:]
    /// Decoding several long strips at once would exceed the memory limit of iOS.
    private static let decodeSemaphore = AsyncSemaphore(isLowMemoryDevice ? 1 : 2)

    private static let session: URLSession = {
        let config = URLSessionConfiguration.ephemeral
        config.urlCache = nil
        config.httpAdditionalHeaders = ["User-Agent": Device.userAgent]
        return URLSession(configuration: config)
    }()

    /// Whether a reader is open that shows the pages.
    private let isAwaited: Bool

    init(isAwaited: Bool = true) {
        self.isAwaited = isAwaited
        try? FileManager.default.createDirectory(at: Self.folder, withIntermediateDirectories: true)
    }

    private func cacheKey(_ page: ReaderPage, _ options: RenderOptions) -> String { "\(page.cacheName) \(page.erasedCopyName ?? "") \(options.name)" }
    /// The original file, or the copy without hidden parts.
    private func visibleFile(_ page: ReaderPage) -> URL { page.erasedCopyName.map { Self.erasedCopyPath(page.cacheName, $0) } ?? Self.path(page.cacheName) }
    func isCached(_ page: ReaderPage) -> Bool { FileManager.default.fileExists(atPath: Self.path(page.cacheName).path) }

    func cachedPage(_ page: ReaderPage, _ options: RenderOptions) -> DecodedPage? {
        let decodedPage = decodedPages.object(forKey: cacheKey(page, options) as NSString)
        if let decodedPage { updateMetadata(page, decodedPage) }
        return decodedPage
    }
    private func updateMetadata(_ page: ReaderPage, _ decodedPage: DecodedPage) {
        (page.gaps, page.panels) = (decodedPage.gaps, decodedPage.panels)
        setSize(page, decodedPage.pageSize)
    }
    private func setSize(_ page: ReaderPage, _ size: CGSize) {
        let previousRatio = page.heightRatio
        page.size = size
        if let previousRatio, abs(previousRatio - size.height / max(size.width, 1)) < 0.002 { return }
        onSizeChanged?(page)
    }
    /// Measures the first cached pages before a chapter shows, to choose its mode. `waitsForDownload` gives two pages up to 0.9 seconds to load.
    func measureFirstPages(_ pages: [ReaderPage], waitsForDownload: Bool) async {
        let awaited = waitsForDownload ? Array(pages.prefix(2)) : []
        for page in awaited where !isCached(page) && downloads[page.cacheName] == nil { startDownload(page) }
        for _ in 0..<30 where !awaited.allSatisfy(isCached) { try? await Task.sleep(for: .seconds(0.03)) }
        for page in pages.prefix(5) {
            if let size = await Self.imageSize(Self.path(page.cacheName)), page.size == nil { setSize(page, size) }
        }
    }
    /// Reads the size of a page before it is visible, so that a long strip doesn't jump while scrolling.
    private func measure(_ page: ReaderPage) async {
        if page.size == nil, let size = await Self.imageSize(visibleFile(page)), page.size == nil { page.size = size } else if !needsSpreadDetection(page) { return }
        // parity: reader.whole-drawings
        if needsSpreadDetection(page) { page.isDoubleSpread = await Self.loadGrayscaleCopy(visibleFile(page)).map(VendettaCore.isDoubleSpread) ?? true }
        onSizeChanged?(page)
    }
    private func needsSpreadDetection(_ page: ReaderPage) -> Bool {
        guard page.isDoubleSpread == nil, let spreadDetectionRatio, let heightRatio = page.heightRatio else { return false }
        return heightRatio < spreadDetectionRatio
    }

    // MARK: Hiding

    /// Erases other hidden parts from now on. `pages` are the open pages, which are checked again in this order.
    func setEraser(_ eraser: Task<PageEraser?, Never>?, for pages: [ReaderPage]) {
        if eraser == nil, self.eraser == nil { return }
        self.eraser = eraser
        eraserRevision += 1
        pendingInpaints = []
        for page in pages {
            page.neighborPartialMatches = []
            // If the file is missing, no check is possible, but nothing is hidden on the page anymore either.
            if eraser == nil, !isCached(page) { applyEraseResult(nil, to: page) }
        }
        eraseAllTask?.cancel()
        eraseAllTask = Task { for page in pages where !Task.isCancelled { await eraseHiddenParts(page) } }
    }

    /// Has to run before the page is decoded, so that hidden parts are never visible.
    func eraseHiddenParts(_ page: ReaderPage) async {
        // The system may have deleted the copy.
        if let erasedCopyName = page.erasedCopyName, !FileManager.default.fileExists(atPath: Self.erasedCopyPath(page.cacheName, erasedCopyName).path) { page.checkedRevision = -1 }
        while page.checkedRevision != eraserRevision, isCached(page), !page.isDiscarded, !Task.isCancelled {
            let (revision, eraser, neighborPartialMatches) = (eraserRevision, eraser, page.neighborPartialMatches)
            let task = eraseTasks[page.cacheName] ?? Task {
                var result: PageCleaner.Result?
                if let eraser = await eraser?.value { result = await PageCleaner.shared.clean(page.cacheName, eraser, neighborPartialMatches) }
                if let erased = result?.pageToInpaint, revision == eraserRevision, neighborPartialMatches == page.neighborPartialMatches {
                    // Most phones finish within this time, and the page never shows the hidden part.
                    page.checkedRevision = -1
                    queueInpainting(page, erased)
                    let start = ContinuousClock.now
                    while pendingInpaints.contains(where: { $0.page == page }), ContinuousClock.now - start < .seconds(0.7) { try? await Task.sleep(for: .seconds(0.03)) }
                    if page.checkedRevision == eraserRevision { result = nil }
                }
                if page.isDiscarded { return }
                eraseTasks[page.cacheName] = nil
                // `eraser` or `neighborPartialMatches` may have changed meanwhile.
                if revision == eraserRevision, neighborPartialMatches == page.neighborPartialMatches, page.checkedRevision != eraserRevision { applyEraseResult(result, to: page) }
            }
            eraseTasks[page.cacheName] = task
            await task.value
        }
    }
    private func applyEraseResult(_ result: PageCleaner.Result?, to page: ReaderPage) {
        let old = (page.erasedCopyName, page.isEmpty)
        page.checkedRevision = eraserRevision
        (page.erasedCopyName, page.isEmpty, page.erasedHashes) = (result?.name, result?.isEmpty ?? false, result?.found ?? [])
        for match in result?.partialMatches ?? [] {
            guard let next = onPartialMatch?(page, match) else { continue }
            next.checkedRevision = -1
            Task { await eraseHiddenParts(next) }
        }
        guard old != (page.erasedCopyName, page.isEmpty) else { return }
        // A visible page keeps its size until the new image is decoded.
        if !page.isLoaded { page.size = nil }
        onErased?(page)
    }

    /// Inpaints one page at a time, in reading order.
    private func queueInpainting(_ page: ReaderPage, _ erased: ErasedPage) {
        pendingInpaints.removeAll { $0.page == page }
        pendingInpaints.append((page, erased, eraserRevision))
        inpaintTask = inpaintTask ?? Task {
            while let next = pendingInpaints.min(by: { loadPriority($0.page) < loadPriority($1.page) }), !isClosed {
                let result = await PageCleaner.shared.inpaint(next.page.cacheName, next.erased)
                // The hidden parts may have changed meanwhile.
                guard let index = pendingInpaints.firstIndex(where: { $0.page == next.page && $0.erased == next.erased && $0.revision == next.revision }) else { continue }
                if let result { applyEraseResult(result, to: next.page) }
                pendingInpaints.remove(at: index)
            }
            inpaintTask = nil
        }
    }
    private func loadPriority(_ page: ReaderPage) -> Int { pagesToLoad.firstIndex(of: page) ?? .max }

    /// Makes sure that the file is cached and its hidden parts are erased.
    private func prepareFile(_ page: ReaderPage, waitsForRetry: Bool = false) async throws {
        try await fetch(page, waitsForRetry: waitsForRetry)
        await eraseHiddenParts(page)
    }

    /// A small grayscale copy to compare the page with others.
    func grayscaleCopy(_ page: ReaderPage) async throws -> GrayscaleImage {
        try await prepareFile(page)
        guard let copy = await Self.loadGrayscaleCopy(visibleFile(page)) else { throw Self.notAnImageError }
        return copy
    }

    /// The uncropped page, a grayscale copy to find edges in, and the file of both.
    func loadForErasing(_ page: ReaderPage) async throws -> (decodedPage: DecodedPage, copy: GrayscaleImage, file: URL) {
        try await prepareFile(page)
        let path = visibleFile(page)
        guard let copy = await Self.loadGrayscaleCopy(path) else { throw Self.notAnImageError }
        return (try await Self.decodeSemaphore.wait { try await Self.decodePage(path, RenderOptions(), maxWidth: Self.maxWidth) }, copy, path)
    }

    /// Retries until it succeeds or is canceled. Meanwhile, `page.error` has the error.
    func decodedPage(_ page: ReaderPage, _ options: RenderOptions) async throws -> DecodedPage {
        while true {
            if let cached = cachedPage(page, options) { return cached }
            try await prepareFile(page, waitsForRetry: true)
            let (key, path) = (cacheKey(page, options), visibleFile(page))
            let task = decodeTasks[key] ?? startDecoding(page, options, path, key)
            do {
                let result = try await task.value
                // `reload` was called meanwhile.
                if task.isCancelled { throw CancellationError() }
                // More was hidden meanwhile, which is still visible in this image.
                if path != visibleFile(page) { continue }
                updateMetadata(page, result)
                return result
            } catch {
                if error is CancellationError || Task.isCancelled { throw CancellationError() }
            }
        }
    }
    private func startDecoding(_ page: ReaderPage, _ options: RenderOptions, _ path: URL, _ key: String) -> Task<DecodedPage, Error> {
        let limit = options.fullSize ? nil : Self.maxWidth
        let revision = loadRevision
        let task = Task {
            defer { if !Task.isCancelled { decodeTasks[key] = nil } }
            do {
                let decodedPage = try await Self.decodeSemaphore.wait {
                    // Other pages may have become more important. A visible page requests it again.
                    if revision != loadRevision, !pagesToLoad.isEmpty, !pagesToLoad.contains(page) { throw CancellationError() }
                    return try await Self.decodePage(path, options, maxWidth: limit)
                }
                try Task.checkCancellation()
                decodedPages.setObject(decodedPage, forKey: key as NSString, cost: decodedPage.bytes)
                cachedKeys[page.cacheName, default: []].insert(key)
                retryTracker.recordSuccess(page: page.cacheName)
                if page.error != nil { page.error = nil }
                return decodedPage
            } catch is CancellationError {
                throw CancellationError()
            } catch {
                // The file isn't an image, so it has to be downloaded again. Not if just the copy without hidden parts was deleted.
                if !Task.isCancelled, path == visibleFile(page), FileManager.default.fileExists(atPath: path.path) {
                    deleteFile(page)
                    handleFailure(page, nil)
                }
                throw error
            }
        }
        decodeTasks[key] = task
        return task
    }

    // parity: reader.zoom
    /// For zooming in. Not cached, as it takes as much memory as several pages. Nil if the file has no higher resolution.
    func fullResolutionPage(_ page: ReaderPage, _ options: RenderOptions, sharperThan current: DecodedPage) async -> DecodedPage? {
        let path = visibleFile(page)
        let decodedPage = try? await Self.decodeSemaphore.wait { try await Self.decodePage(path, options, maxWidth: Self.maxWidth * 2.5, maxPixels: Self.maxPixels / 2) }
        return decodedPage.flatMap { $0.size.width > current.size.width ? $0 : nil }
    }

    /// The image file, without the hidden parts.
    func originalData(_ page: ReaderPage) async throws -> Data {
        try await prepareFile(page)
        return try await Self.read(visibleFile(page))
    }

    /// Scaled down and cropped for a cover. `centerY` is the center of the crop, from 0 to 1.
    func cover(_ page: ReaderPage, centerY: Double) async throws -> Data {
        try await prepareFile(page)
        return try await Self.cover(visibleFile(page), centerY)
    }

    /// The visible part of a long page, or the whole page, in full resolution. Text recognition fails for very long images.
    func visibleCrop(_ page: ReaderPage, centerY: Double) async throws -> UIImage {
        try await prepareFile(page)
        return try await Self.visibleCrop(visibleFile(page), centerY)
    }

    /// The visible crop as JPEG data for a favorite page.
    func favoriteImage(_ page: ReaderPage, centerY: Double) async throws -> Data {
        guard let data = await Self.jpegData(try await visibleCrop(page, centerY: centerY)) else { throw Self.notAnImageError }
        return data
    }

    func thumbnail(_ page: ReaderPage, pixels: Int) async throws -> UIImage {
        thumbnailRequests.insert(page.cacheName)
        defer { thumbnailRequests.remove(page.cacheName) }
        // Pages to read have priority.
        while !isCached(page), downloads.count >= 4 { try await Task.sleep(for: .seconds(0.15)) }
        try await prepareFile(page, waitsForRetry: true)
        return try await Self.downscaledImage(visibleFile(page), pixels)
    }

    /// Loads these pages in this order and cancels other downloads. `pagesToDecode` are also decoded before they are visible.
    func load(_ pages: [ReaderPage], decoding pagesToDecode: [ReaderPage], _ options: RenderOptions) {
        (pagesToLoad, self.pagesToDecode) = (pages, (pagesToDecode, options))
        loadRevision += 1
        for (file, task) in decodeAheadTasks where !pagesToDecode.contains(where: { $0.cacheName == file }) {
            task.cancel()
            decodeAheadTasks[file] = nil
        }
        let files = Set(pages.map(\.cacheName))
        for (file, task) in downloads where !files.contains(file) && !thumbnailRequests.contains(file) {
            task.cancel()
            downloads[file] = nil
        }
        queue = []
        for page in pages where downloads[page.cacheName] == nil {
            if !isCached(page) {
                // Failed downloads are retried separately.
                if failedPages[page.cacheName] == nil { queue.append(page) }
            } else if page.size == nil || page.checkedRevision != eraserRevision || needsSpreadDetection(page) {
                Task {
                    await eraseHiddenParts(page)
                    await measure(page)
                }
            }
        }
        startNextDownloads()
        pagesToDecode.forEach(decodeAhead)
    }
    /// Does nothing until the page is downloaded.
    private func decodeAhead(_ page: ReaderPage) {
        let options = pagesToDecode.options
        guard pagesToDecode.pages.contains(page), decodeAheadTasks[page.cacheName] == nil, isCached(page), cachedPage(page, options) == nil else { return }
        decodeAheadTasks[page.cacheName] = Task {
            // The visible page has to be decoded first. Otherwise it would wait for this one.
            let visiblePage = pagesToLoad.first ?? page
            for _ in 0..<60 where !visiblePage.isLoaded { try? await Task.sleep(for: .seconds(0.03)) }
            _ = try? await decodedPage(page, options)
            if !Task.isCancelled { decodeAheadTasks[page.cacheName] = nil }
        }
    }
    /// Keeps only the visible pages, as memory is low.
    func clear() {
        decodedPages.removeAllObjects()
        cachedKeys = [:]
    }

    /// Deletes the files of a page, so that it is downloaded again.
    func reload(_ page: ReaderPage) {
        downloads[page.cacheName]?.cancel()
        downloads[page.cacheName] = nil
        for (key, task) in decodeTasks where key.hasPrefix("\(page.cacheName) ") {
            task.cancel()
            decodeTasks[key] = nil
        }
        deleteFile(page)
        (page.size, page.isLoaded, page.progress, page.error) = (nil, false, 0, nil)
        failedPages.removeValue(forKey: page.cacheName)?.retryTask.cancel()
        cachedKeys.removeValue(forKey: page.cacheName)?.forEach { decodedPages.removeObject(forKey: $0 as NSString) }
    }

    /// Keeps downloaded pages, but not their copies without hidden parts.
    private func deleteFile(_ page: ReaderPage) {
        if let erasedCopyName = page.erasedCopyName { try? FileManager.default.removeItem(at: Self.erasedCopyPath(page.cacheName, erasedCopyName)) }
        if page.url != nil { try? FileManager.default.removeItem(at: Self.path(page.cacheName)) }
        (page.erasedCopyName, page.checkedRevision) = (nil, eraser == nil ? eraserRevision : -1)
    }

    /// Has to be called when the chapters of these pages are closed.
    func cancel(_ pages: [ReaderPage]) {
        for page in pages { page.isDiscarded = true }
        (queue, pagesToLoad, pendingInpaints, pagesToDecode.pages) = ([], [], [], [])
        eraseAllTask?.cancel()
        decodeAheadTasks.values.forEach { $0.cancel() }
        downloads.values.forEach { $0.cancel() }
        eraseTasks.values.forEach { $0.cancel() }
        decodeTasks.values.forEach { $0.cancel() }
        failedPages.values.forEach { $0.retryTask.cancel() }
        (downloads, eraseTasks, failedPages, decodeTasks, decodeAheadTasks) = ([:], [:], [:], [:], [:])
    }

    /// After this, the loader can't be used anymore.
    func close(_ pages: [ReaderPage]) {
        isClosed = true
        cancel(pages)
        eraser?.cancel()
        inpaintTask?.cancel()
    }

    private func startNextDownloads() {
        while downloads.count < 4, !queue.isEmpty {
            let page = queue.removeFirst()
            if downloads[page.cacheName] == nil, !isCached(page) { startDownload(page) }
        }
    }
    @discardableResult
    private func startDownload(_ page: ReaderPage) -> Task<Void, Error> {
        let task = Task {
            do {
                try await download(page)
                try Task.checkCancellation()
            } catch {
                // The caller that canceled it has already removed the task.
                if Task.isCancelled { throw CancellationError() }
                downloads[page.cacheName] = nil
                handleFailure(page, error.core)
                startNextDownloads()
                throw error
            }
            // The next download can start, even if nothing awaits this task.
            downloads[page.cacheName] = nil
            startNextDownloads()
            await eraseHiddenParts(page)
            await measure(page)
            decodeAhead(page)
        }
        downloads[page.cacheName] = task
        return task
    }

    /// Downloads pages before the reader is open. A running download is finished even if the task is canceled.
    static func preload(_ chapter: String, _ pages: [PageImage]) async {
        let (loader, pages) = (PageLoader(isAwaited: false), pages.enumerated().map { ReaderPage(chapter: chapter, index: $0, $1) })
        for page in pages where !Task.isCancelled {
            guard (try? await loader.fetch(page, waitsForRetry: false)) != nil else { break }
        }
        loader.close(pages)
    }

    private func fetch(_ page: ReaderPage, waitsForRetry: Bool) async throws {
        while true {
            if isClosed || page.isDiscarded { throw CancellationError() }
            if let failedPage = failedPages[page.cacheName] {
                if !waitsForRetry { throw failedPage.error }
                await failedPage.retryTask.value
                try Task.checkCancellation()
            } else if isCached(page) {
                return
            } else {
                do { try await (downloads[page.cacheName] ?? startDownload(page)).value } catch {
                    if error is CancellationError || !waitsForRetry { throw error }
                }
            }
        }
    }

    // MARK: Failures

    // parity: reader.retries
    /// Schedules the next attempt. `error` is nil if the file isn't an image.
    private func handleFailure(_ page: ReaderPage, _ error: CoreError?) {
        let failure = retryTracker.recordFailure(chapter: page.chapter, page: page.cacheName, error: error, isDownloaded: page.url == nil)
        let pageError = error ?? Self.notAnImageError
        if failure.showsError { page.error = pageError }
        failedPages[page.cacheName]?.retryTask.cancel()
        failedPages[page.cacheName] = FailedPage(page: page, error: pageError, retryTask: Task {
            try? await Task.sleep(for: .seconds(failure.retryAfterSeconds ?? 86_400))
            if !Task.isCancelled { retry(page) }
        })
        if failure.needsNewUrls { onUrlsExpired?(page.chapter) }
    }
    private func retry(_ page: ReaderPage) {
        failedPages.removeValue(forKey: page.cacheName)?.retryTask.cancel()
        // Pages that aren't needed anymore aren't loaded again.
        if pagesToLoad.contains(page), !isCached(page) {
            queue.insert(page, at: 0)
            startNextDownloads()
        }
    }
    /// Retries all failed pages immediately.
    func retryAll() {
        retryTracker.reset()
        for failedPage in failedPages.values {
            failedPage.page.error = nil
            retry(failedPage.page)
        }
    }
    /// Has to be called when these pages have new URLs.
    func urlsRenewed(_ pages: [ReaderPage]) {
        guard let chapter = pages.first?.chapter else { return }
        retryTracker.replacePages(chapter: chapter, pages: pages.map(\.cacheName))
        for page in pages where failedPages[page.cacheName] != nil {
            page.error = nil
            retry(page)
        }
    }

    private func download(_ page: ReaderPage) async throws {
        guard let url = page.url else { throw CoreError.Plugin(reason: T.downloads.pageNotHere) }
        let body: Data
        if url.scheme == ExtensionImage.scheme {
            body = try await ExtensionImage.load(url, isAwaited: isAwaited)
        } else {
            page.progress = 0
            let request = URLRequest(url: url, timeoutInterval: retryTracker.timeout(page: page.cacheName, isDirect: page.isDirect))
            let (data, response) = try await Self.session.checked(request, isAwaited: isAwaited) { part in
                // The progress is reported far more often than the ring can show it.
                Task { @MainActor in if part - page.progress > 0.02 || part == 1 { page.progress = part } }
            }
            if SiteCheck.isSiteCheck(response) { throw CoreError.Challenge(url: (response.url ?? url).absoluteString) }
            guard response.statusCode == 200 else { throw CoreError.Http(status: UInt16(clamping: response.statusCode)) }
            body = data
        }
        try Task.checkCancellation()
        try await Self.write(body, to: Self.path(page.cacheName))
    }
}

/// Limits how many tasks run at the same time.
final class AsyncSemaphore {
    private var freeCount: Int
    private var waiting: [CheckedContinuation<Void, Never>] = []
    init(_ count: Int) { freeCount = count }

    func wait<T>(_ work: () async throws -> T) async throws -> T {
        if freeCount > 0 { freeCount -= 1 } else { await withCheckedContinuation { waiting.append($0) } }
        defer { if waiting.isEmpty { freeCount += 1 } else { waiting.removeFirst().resume() } }
        try Task.checkCancellation()
        return try await work()
    }
}
