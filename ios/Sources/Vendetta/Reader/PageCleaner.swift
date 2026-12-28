import ImageIO
import UIKit
import VendettaCore

/// Erases the hidden parts from pages. One page at a time, as each needs twice the memory of its image.
// parity: reader.hide-page
actor PageCleaner {
    static let shared = PageCleaner()
    nonisolated struct Result: Sendable {
        /// The name of the copy without hidden parts. Nil if the page stays as it is, or is empty.
        let name: String?
        let isEmpty: Bool
        let found: [ImageHash]
        let partialMatches: [PartialMatch]
        /// Set if parts of the page still have to be inpainted. They are visible until then.
        var pageToInpaint: ErasedPage?
    }

    /// Nil if nothing on the page is hidden. `neighborPartialMatches` are hidden parts that are cut off at the edges of neighboring pages.
    func clean(_ file: String, _ eraser: PageEraser, _ neighborPartialMatches: [PartialMatch]) -> Result? {
        let path = PageLoader.path(file)
        guard let copy = PageLoader.grayscaleCopy(path), let page = eraser.erase(copy: copy, neighborPartialMatches: neighborPartialMatches) else { return nil }
        if page.isEmpty { return Result(name: nil, isEmpty: true, found: page.matches, partialMatches: page.partialMatches) }
        if !page.inpaintedRects.isEmpty, let name = existingCopy(file, page.inpaintedCacheKey) { return Result(name: name, isEmpty: false, found: page.matches, partialMatches: page.partialMatches) }
        let pageToInpaint = page.inpaintedRects.isEmpty ? nil : page
        if !page.hasRemovals { return Result(name: nil, isEmpty: false, found: page.matches, partialMatches: page.partialMatches, pageToInpaint: pageToInpaint) }
        let name = existingCopy(file, page.cacheKey) ?? autoreleasepool(invoking: { PageLoader.fullSizeImage(path).flatMap { Self.erasedImage($0, page, copy.originalWidth, []) } }).flatMap { saveCopy($0, file, page.cacheKey) }
        return name.map { Result(name: $0, isEmpty: false, found: page.matches, partialMatches: page.partialMatches, pageToInpaint: pageToInpaint) }
    }

    /// Inpaints the remaining hidden parts. Nil if that failed.
    func inpaint(_ file: String, _ page: ErasedPage) async -> Result? {
        let path = PageLoader.path(file)
        guard let width = await PageLoader.imageSize(path).map({ UInt32($0.width) }) else { return nil }
        // Inpainting takes a while, and other pages need the memory. So the image is decoded again afterward.
        let inputs = autoreleasepool { PageLoader.fullSizeImage(path).map { image in page.inpaintedRects.compactMap { Self.inpaintingInput(image, $0, width) } } } ?? []
        guard inputs.count == page.inpaintedRects.count else { return nil }
        var patches: [(CGImage, CGRect)] = []
        for input in inputs {
            guard let patch = await InpaintingWorker.shared.inpaint(input) else { return nil }
            patches.append((patch, CGRect(x: Int(input.area.x), y: Int(input.area.y), width: Int(input.area.width), height: Int(input.area.height))))
        }
        return autoreleasepool { PageLoader.fullSizeImage(path).flatMap { Self.erasedImage($0, page, width, patches) } }
            .flatMap { saveCopy($0, file, page.inpaintedCacheKey) }.map { Result(name: $0, isEmpty: false, found: page.matches, partialMatches: page.partialMatches) }
    }
    /// `area` is in pixels of the file, which has this width. Very large images are decoded at a lower resolution.
    private static func inpaintingInput(_ image: CGImage, _ area: PixelRect, _ width: UInt32) -> InpaintingInput? {
        let scale = CGFloat(image.width) / CGFloat(max(width, 1))
        func pixel(_ value: UInt32, _ limit: Int) -> UInt32 { UInt32(min(Int((CGFloat(value) * scale).rounded()), limit)) }
        let (x, y) = (pixel(area.x, image.width), pixel(area.y, image.height))
        let frame = PixelRect(x: x, y: y, width: pixel(area.x + area.width, image.width) - x, height: pixel(area.y + area.height, image.height) - y)
        return frame.width > 0 && frame.height > 0 ? InpaintingInput(image, frame) : nil
    }

    /// The name includes the file size, as a new download of a chapter can have other pages with the same names.
    private func copyName(_ file: String, _ name: String) -> String {
        "\(name)-\((try? FileManager.default.attributesOfItem(atPath: PageLoader.path(file).path)[.size] as? Int) ?? 0)"
    }
    /// The name of an existing copy.
    private func existingCopy(_ file: String, _ name: String) -> String? {
        let name = copyName(file, name)
        let copy = PageLoader.erasedCopyPath(file, name)
        guard FileManager.default.fileExists(atPath: copy.path) else { return nil }
        // `trim` deletes the oldest files first, and the original counts as used, too.
        for url in [PageLoader.path(file), copy] { try? FileManager.default.setAttributes([.modificationDate: Date.now], ofItemAtPath: url.path) }
        return name
    }
    private func saveCopy(_ data: Data, _ file: String, _ name: String) -> String? {
        let name = copyName(file, name)
        try? FileManager.default.setAttributes([.modificationDate: Date.now], ofItemAtPath: PageLoader.path(file).path)
        try? FileManager.default.createDirectory(at: PageLoader.folder, withIntermediateDirectories: true)
        do { try data.write(to: PageLoader.erasedCopyPath(file, name), options: .atomic) } catch { return nil }
        return name
    }

    /// The page without its hidden parts, as JPEG data. `patches` are the inpainted areas.
    private static func erasedImage(_ image: CGImage, _ page: ErasedPage, _ width: UInt32, _ patches: [(CGImage, CGRect)]) -> Data? {
        // The rows are in pixels of the file. Very large images are decoded at a lower resolution.
        let scale = CGFloat(image.width) / CGFloat(max(width, 1))
        func pixel(_ value: UInt32) -> Int { Int((CGFloat(value) * scale).rounded()) }
        let rows = page.keptRows.map { (top: pixel($0.start), bottom: min(pixel($0.end), image.height)) }.filter { $0.bottom > $0.top }
        let totalHeight = rows.reduce(0) { $0 + $1.bottom - $1.top }
        guard totalHeight > 0, let space = CGColorSpace(name: CGColorSpace.sRGB),
              let context = CGContext(data: nil, width: image.width, height: totalHeight, bitsPerComponent: 8, bytesPerRow: 0, space: space,
                                      bitmapInfo: CGImageAlphaInfo.noneSkipFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue) else { return nil }
        context.setFillColor(gray: 1, alpha: 1)
        context.fill(CGRect(x: 0, y: 0, width: image.width, height: totalHeight))
        var y = 0
        for row in rows {
            let height = row.bottom - row.top
            // The y axis of Core Graphics points up.
            context.saveGState()
            context.clip(to: CGRect(x: 0, y: totalHeight - y - height, width: image.width, height: height))
            context.translateBy(x: 0, y: CGFloat(totalHeight - y + row.top - image.height))
            context.draw(image, in: CGRect(x: 0, y: 0, width: image.width, height: image.height))
            for (patch, rect) in patches {
                context.draw(patch, in: CGRect(x: rect.minX, y: CGFloat(image.height) - rect.maxY, width: rect.width, height: rect.height))
            }
            for filled in page.filledRects {
                let (left, top) = (pixel(filled.x), pixel(filled.y))
                let rect = CGRect(x: left, y: top, width: pixel(filled.x + filled.width) - left, height: pixel(filled.y + filled.height) - top)
                guard let (patch, around) = filledPatch(image, rect) else { continue }
                context.draw(patch, in: CGRect(x: around.minX, y: CGFloat(image.height) - around.maxY, width: around.width, height: around.height))
            }
            context.restoreGState()
            y += height
        }
        return context.makeImage().flatMap { UIImage(cgImage: $0).jpegData(compressionQuality: 0.95) }
    }

    /// A white canvas, as the core would treat transparent pixels as black. It has 4 bytes per pixel, as the core expects.
    static func whiteContext(_ width: Int, _ height: Int) -> CGContext? {
        guard let space = CGColorSpace(name: CGColorSpace.sRGB),
              let context = CGContext(data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: width * 4, space: space,
                                      bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue) else { return nil }
        context.setFillColor(gray: 1, alpha: 1)
        context.fill(CGRect(x: 0, y: 0, width: width, height: height))
        return context
    }

    /// Fills `area` with the colors around it. Returns the filled patch and its position.
    private static func filledPatch(_ image: CGImage, _ area: CGRect) -> (CGImage, CGRect)? {
        let all = CGRect(x: 0, y: 0, width: image.width, height: image.height)
        let (inside, around) = (area.intersection(all), area.insetBy(dx: -1, dy: -1).intersection(all))
        guard !inside.isEmpty, let patch = image.cropping(to: around), let context = whiteContext(patch.width, patch.height) else { return nil }
        context.draw(patch, in: CGRect(x: 0, y: 0, width: patch.width, height: patch.height))
        guard let pixels = context.data else { return nil }
        let frame = PixelRect(x: UInt32(inside.minX - around.minX), y: UInt32(inside.minY - around.minY), width: UInt32(inside.width), height: UInt32(inside.height))
        let new = smoothFill(pixels: Data(bytes: pixels, count: patch.width * patch.height * 4), width: UInt32(patch.width), inside: frame)
        new.withUnsafeBytes { if let from = $0.baseAddress { pixels.copyMemory(from: from, byteCount: $0.count) } }
        return context.makeImage().map { ($0, around) }
    }
}

extension PageLoader {
    @concurrent
    nonisolated static func loadGrayscaleCopy(_ path: URL) async -> GrayscaleImage? { grayscaleCopy(path) }

    /// Nil for animated images, too.
    nonisolated static func grayscaleCopy(_ path: URL) -> GrayscaleImage? {
        guard let source = CGImageSourceCreateWithURL(path as CFURL, nil), CGImageSourceGetCount(source) == 1, let (width, height) = pixelSize(source) else { return nil }
        let image = CGImageSourceCreateThumbnailAtIndex(source, 0, [
            kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceShouldCacheImmediately: true, kCGImageSourceThumbnailMaxPixelSize: (max(width, height) * min(400 / width, 1)).rounded(.up),
        ] as [CFString: Any] as CFDictionary)
        return image.flatMap { grayscaleCopy($0, originalSize: (Int(width), Int(height))) }
    }

    /// Upright, in the highest resolution that fits into memory.
    nonisolated static func fullSizeImage(_ path: URL) -> CGImage? {
        guard let source = CGImageSourceCreateWithURL(path as CFURL, nil), let (width, height) = pixelSize(source) else { return nil }
        let scale = min((maxPixels / max(width * height, 1)).squareRoot(), 1)
        return CGImageSourceCreateThumbnailAtIndex(source, 0, [
            kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceShouldCacheImmediately: true, kCGImageSourceThumbnailMaxPixelSize: max(width, height) * scale,
        ] as [CFString: Any] as CFDictionary)
    }

    /// The size of the upright image.
    nonisolated private static func pixelSize(_ source: CGImageSource) -> (width: CGFloat, height: CGFloat)? {
        guard let info = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
              let width = info[kCGImagePropertyPixelWidth] as? CGFloat, let height = info[kCGImagePropertyPixelHeight] as? CGFloat, width > 0, height > 0 else { return nil }
        return (info[kCGImagePropertyOrientation] as? Int ?? 1) >= 5 ? (height, width) : (width, height)
    }

    /// A small JPEG image of an area, for the list of hidden parts.
    @concurrent
    nonisolated static func croppedThumbnail(_ path: URL, _ area: PixelRect, of copy: GrayscaleImage) async throws -> Data {
        guard let image = fullSizeImage(path) else { throw notAnImageError }
        let scale = CGFloat(image.width) / CGFloat(max(copy.originalWidth, 1))
        let rect = CGRect(x: CGFloat(area.x) * scale, y: CGFloat(area.y) * scale, width: CGFloat(area.width) * scale, height: CGFloat(area.height) * scale)
        guard let cropped = image.cropping(to: rect.integral) else { throw notAnImageError }
        let shrink = min(480 / CGFloat(max(cropped.width, cropped.height)), 1)
        let format = UIGraphicsImageRendererFormat()
        (format.scale, format.opaque) = (1, true)
        let size = CGSize(width: max(CGFloat(cropped.width) * shrink, 1).rounded(), height: max(CGFloat(cropped.height) * shrink, 1).rounded())
        return UIGraphicsImageRenderer(size: size, format: format).jpegData(withCompressionQuality: 0.7) { context in
            UIColor.white.setFill()
            context.fill(CGRect(origin: .zero, size: size))
            UIImage(cgImage: cropped).draw(in: CGRect(origin: .zero, size: size))
        }
    }
}
