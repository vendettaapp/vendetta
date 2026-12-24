import CryptoKit
import ImageIO
import SwiftUI
import VendettaCore

/// Downloads images, shrinks them to the size they are shown at, and keeps both forms.
actor ImageLoader {
    static let shared = ImageLoader()

    private let session: URLSession = {
        let config = URLSessionConfiguration.default
        config.urlCache = URLCache(memoryCapacity: 0, diskCapacity: 500 << 20)
        config.requestCachePolicy = .returnCacheDataElseLoad
        config.httpAdditionalHeaders = ["User-Agent": Device.userAgent]
        return URLSession(configuration: config)
    }()
    /// In bytes, on disk.
    var kept: Int { session.configuration.urlCache?.currentDiskUsage ?? 0 }
    func clear() {
        session.configuration.urlCache?.removeAllCachedResponses()
        Self.memory.removeAllObjects()
    }

    private var loading: [String: Task<UIImage, Error>] = [:]

    nonisolated(unsafe) private static let memory: NSCache<NSString, UIImage> = {
        let cache = NSCache<NSString, UIImage>()
        cache.totalCostLimit = 120 << 20
        return cache
    }()

    nonisolated static func key(_ url: URL, _ pixels: Int) -> String { "\(pixels) \(url.absoluteString)" }
    nonisolated static func ready(_ url: URL, pixels: Int) -> UIImage? {
        memory.object(forKey: key(url, pixels) as NSString)
    }

    /// As it was sent.
    func data(_ url: URL) async throws -> Data { try await Self.data(url, session) }
    private nonisolated static func data(_ url: URL, _ session: URLSession) async throws -> Data {
        if url.scheme == ExtensionImage.scheme {
            // The reader's own files are here anyway.
            if url.host() == "files" { return try await ExtensionImage.load(url) }
            // Kept like any other cover: the library shows them at every start, and without a connection.
            let cache = session.configuration.urlCache
            let key = SHA256.hash(data: Data(url.absoluteString.utf8)).map { String(format: "%02x", $0) }.joined()
            let place = URL(string: "https://extension.invalid/\(key)")!
            if let kept = cache?.cachedResponse(for: URLRequest(url: place)) { return kept.data }
            let data = try await ExtensionImage.load(url)
            let headers = ["Cache-Control": "max-age=31536000", "Content-Length": "\(data.count)"]
            if let answer = HTTPURLResponse(url: place, statusCode: 200, httpVersion: "HTTP/1.1", headerFields: headers) {
                cache?.storeCachedResponse(CachedURLResponse(response: answer, data: data), for: URLRequest(url: place))
            }
            return data
        }
        // The reader's own pictures.
        if url.isFileURL { return try Data(contentsOf: url) }
        let (body, response) = try await session.checked(URLRequest(url: url))
        if response.statusCode != 200 { throw URLError(.badServerResponse) }
        return body
    }

    func image(_ url: URL, pixels: Int) async throws -> UIImage {
        let key = Self.key(url, pixels)
        if let image = Self.ready(url, pixels: pixels) { return image }
        if let task = loading[key] { return try await task.value }
        let task = Task.detached(priority: .userInitiated) { [session] in
            let data = try await Self.data(url, session)
            let options: [CFString: Any] = [
                kCGImageSourceCreateThumbnailFromImageAlways: true,
                kCGImageSourceCreateThumbnailWithTransform: true,
                kCGImageSourceShouldCacheImmediately: true,
                kCGImageSourceThumbnailMaxPixelSize: pixels,
            ]
            guard let source = CGImageSourceCreateWithData(data as CFData, nil),
                  let image = CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary)
            else { throw URLError(.cannotDecodeContentData) }
            return UIImage(cgImage: image)
        }
        loading[key] = task
        defer { loading[key] = nil }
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

    static func load(_ url: URL) async throws -> Data {
        guard let core else { throw URLError(.unsupportedURL) }
        return try await core.extensionImage(address: url.absoluteString)
    }
}
