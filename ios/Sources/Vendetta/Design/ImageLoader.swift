import CryptoKit
import ImageIO
import SwiftUI
import VendettaCore

/// Downloads images, shrinks them to the size they are shown at, and keeps both forms.
actor ImageLoader {
    static let shared = ImageLoader()

    private let session = makeSession(URLCache(memoryCapacity: 0, diskCapacity: 500 << 20))
    /// Covers of the library, so that browsing never pushes them out. They stay when the others are cleared.
    // parity: library.covers-stay
    private let librarySession: URLSession = {
        var folder = URL.applicationSupportDirectory.appending(path: "covers")
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        // They can be had again.
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        try? folder.setResourceValues(values)
        return makeSession(URLCache(memoryCapacity: 0, diskCapacity: 500 << 20, directory: folder))
    }()
    /// Not known yet right after the start.
    private var libraryCoverUrls: Set<String>?
    func setLibraryCovers(_ covers: [String]) { libraryCoverUrls = Set(covers) }
    private func session(for url: URL) -> URLSession {
        let request = URLRequest(url: Self.cacheUrl(url))
        guard let libraryCoverUrls else { return librarySession.configuration.urlCache?.cachedResponse(for: request) == nil ? session : librarySession }
        guard libraryCoverUrls.contains(url.absoluteString) else { return session }
        // It was looked at before it came to the library.
        if let cache = librarySession.configuration.urlCache, cache.cachedResponse(for: request) == nil, let known = session.configuration.urlCache?.cachedResponse(for: request) {
            cache.storeCachedResponse(known, for: request)
        }
        return librarySession
    }
    /// The url under which the caches store an image. Images of sources don't have a web url.
    private nonisolated static func cacheUrl(_ url: URL) -> URL {
        guard url.scheme == ExtensionImage.scheme else { return url }
        let key = SHA256.hash(data: Data(url.absoluteString.utf8)).map { String(format: "%02x", $0) }.joined()
        return URL(string: "https://extension.invalid/\(key)")!
    }

    private static func makeSession(_ cache: URLCache) -> URLSession {
        let config = URLSessionConfiguration.default
        config.urlCache = cache
        config.requestCachePolicy = .returnCacheDataElseLoad
        config.httpAdditionalHeaders = ["User-Agent": Device.userAgent]
        return URLSession(configuration: config)
    }
    /// In bytes, on disk.
    var diskUsage: Int { session.configuration.urlCache?.currentDiskUsage ?? 0 }
    func clear() {
        session.configuration.urlCache?.removeAllCachedResponses()
        Self.memory.removeAllObjects()
    }

    private var activeLoads: [String: Task<UIImage, Error>] = [:]

    nonisolated(unsafe) private static let memory: NSCache<NSString, UIImage> = {
        let cache = NSCache<NSString, UIImage>()
        cache.totalCostLimit = 120 << 20
        return cache
    }()

    nonisolated static func key(_ url: URL, _ pixels: Int) -> String { "\(pixels) \(url.absoluteString)" }
    nonisolated static func cachedImage(_ url: URL, pixels: Int) -> UIImage? {
        memory.object(forKey: key(url, pixels) as NSString)
    }

    /// The file of an image as its site sent it.
    func data(_ url: URL) async throws -> Data { try await Self.data(url, session(for: url)) }
    private nonisolated static func data(_ url: URL, _ session: URLSession) async throws -> Data {
        if url.scheme == ExtensionImage.scheme {
            // The user's own files are here anyway.
            if url.host() == "files" { return try await ExtensionImage.load(url) }
            // Cached like any other cover: the library shows them at every start, and without a connection.
            let cache = session.configuration.urlCache
            let cacheKey = cacheUrl(url)
            if let cached = cache?.cachedResponse(for: URLRequest(url: cacheKey)) { return cached.data }
            let data = try await ExtensionImage.load(url)
            let headers = ["Cache-Control": "max-age=31536000", "Content-Length": "\(data.count)"]
            if let answer = HTTPURLResponse(url: cacheKey, statusCode: 200, httpVersion: "HTTP/1.1", headerFields: headers) {
                cache?.storeCachedResponse(CachedURLResponse(response: answer, data: data), for: URLRequest(url: cacheKey))
            }
            return data
        }
        // The user's own pictures.
        if url.isFileURL { return try Data(contentsOf: url) }
        let (body, response) = try await session.checked(URLRequest(url: url), isAwaited: false)
        if response.statusCode != 200 { throw URLError(.badServerResponse) }
        return body
    }

    func image(_ url: URL, pixels: Int) async throws -> UIImage {
        let key = Self.key(url, pixels)
        if let image = Self.cachedImage(url, pixels: pixels) { return image }
        if let task = activeLoads[key] { return try await task.value }
        let task = Task.detached(priority: .userInitiated) { [session = session(for: url)] in
            let data = try await Self.data(url, session)
            let options: [CFString: Any] = [
                kCGImageSourceCreateThumbnailFromImageAlways: true,
                kCGImageSourceCreateThumbnailWithTransform: true,
                kCGImageSourceShouldCacheImmediately: true,
                kCGImageSourceThumbnailMaxPixelSize: pixels,
            ]
            guard let source = CGImageSourceCreateWithData(data as CFData, nil), (try? source.checkSize()) != nil,
                  let image = CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary)
            else { throw URLError(.cannotDecodeContentData) }
            return UIImage(cgImage: image)
        }
        activeLoads[key] = task
        defer { activeLoads[key] = nil }
        let image = try await task.value
        let cost = image.cgImage.map { $0.bytesPerRow * $0.height } ?? 0
        Self.memory.setObject(image, forKey: key as NSString, cost: cost)
        return image
    }
}

/// Pictures that only their extension can load, because sites want certain headers or scramble them.
nonisolated enum ExtensionImage {
    static let scheme = "extension"
    /// Set when the app starts.
    nonisolated(unsafe) static var core: Vendetta?

    /// `isAwaited` is set for the pages of the open chapter.
    static func load(_ url: URL, isAwaited: Bool = false) async throws -> Data {
        guard let core else { throw URLError(.unsupportedURL) }
        return try await core.fetchExtensionImage(address: url.absoluteString, isAwaited: isAwaited)
    }
}
