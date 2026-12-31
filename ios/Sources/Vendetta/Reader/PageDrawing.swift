import CoreImage
import ImageIO
import UIKit
import VendettaCore

private extension CGImage {
    /// Crops a long page around `centerY`. Nil if the page isn't long.
    nonisolated func cropped(around centerY: Double, for purpose: PageCropPurpose) -> CGImage? {
        let rows = pageCropRows(width: UInt32(width), height: UInt32(height), centerY: centerY, purpose: purpose)
        return rows.end - rows.start == height ? nil : cropping(to: CGRect(x: 0, y: Int(rows.start), width: width, height: Int(rows.end - rows.start)))
    }
}

extension CGImageSource {
    /// Fails if the image has so many pixels that decoding it could end the app. A thumbnail needs all of them, too.
    nonisolated func checkSize() throws {
        guard let info = CGImageSourceCopyPropertiesAtIndex(self, 0, nil) as? [CFString: Any],
              let width = info[kCGImagePropertyPixelWidth] as? Int, let height = info[kCGImagePropertyPixelHeight] as? Int else { return }
        try checkImageSize(width: UInt32(clamping: width), height: UInt32(clamping: height))
    }
}

/// Decodes images. All of it runs outside the main thread.
extension PageLoader {
    @concurrent
    nonisolated static func cover(_ path: URL, _ centerY: Double) async throws -> Data {
        guard let source = CGImageSourceCreateWithURL(path as CFURL, nil),
              let info = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
              var width = info[kCGImagePropertyPixelWidth] as? CGFloat, var height = info[kCGImagePropertyPixelHeight] as? CGFloat, width > 0 else { throw notAnImageError }
        try source.checkSize()
        // The EXIF orientation swaps width and height.
        if let orientation = info[kCGImagePropertyOrientation] as? Int, orientation >= 5 { swap(&width, &height) }
        let options: [CFString: Any] = [
            kCGImageSourceCreateThumbnailFromImageAlways: true,
            kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceThumbnailMaxPixelSize: max(width, height) * min(1000 / width, 1),
        ]
        guard var image = CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary) else { throw notAnImageError }
        image = image.cropped(around: centerY, for: .cover) ?? image
        let format = UIGraphicsImageRendererFormat()
        (format.scale, format.opaque) = (1, true)
        let size = CGSize(width: image.width, height: image.height)
        return UIGraphicsImageRenderer(size: size, format: format).jpegData(withCompressionQuality: 0.85) { context in
            UIColor.white.setFill()
            context.fill(CGRect(origin: .zero, size: size))
            UIImage(cgImage: image).draw(at: .zero)
        }
    }

    @concurrent
    nonisolated static func visibleCrop(_ path: URL, _ centerY: Double) async throws -> UIImage {
        let image = try await downscaledImage(path, 20_000)
        return image.cgImage?.cropped(around: centerY, for: .saving).map { UIImage(cgImage: $0) } ?? image
    }

    @concurrent
    nonisolated static func jpegData(_ image: UIImage) async -> Data? { image.jpegData(compressionQuality: 0.9) }

    /// A higher resolution isn't visible, even when zoomed in a little.
    static var maxWidth: CGFloat {
        let screen = UIScreen.main.nativeBounds.size
        return min(screen.width, screen.height) * 1.5
    }

    /// For a single page. A pixel takes 4 bytes, and a long strip in full resolution can exceed the memory limit of iOS.
    nonisolated static let maxPixels: CGFloat = (isLowMemoryDevice ? 16 : 32) * 1024 * 1024
    /// 3 GB of memory or less.
    nonisolated static let isLowMemoryDevice = ProcessInfo.processInfo.physicalMemory < 3_500_000_000

    nonisolated static var notAnImageError: CoreError { .Plugin(reason: T.downloads.theSourceSentSomethingThat) }
    @concurrent
    nonisolated static func decodePage(_ path: URL, _ options: RenderOptions, maxWidth: CGFloat?, maxPixels: CGFloat = PageLoader.maxPixels) async throws -> DecodedPage {
        guard let source = CGImageSourceCreateWithURL(path as CFURL, nil),
              let info = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
              let width = info[kCGImagePropertyPixelWidth] as? CGFloat, let height = info[kCGImagePropertyPixelHeight] as? CGFloat
        else { throw notAnImageError }
        try source.checkSize()
        try Task.checkCancellation()
        // A wide page can fill two screens side by side.
        let limit = maxWidth.map { width > height ? $0 * 2 : $0 }
        let maxScale = min((maxPixels / max(width * height, 1)).squareRoot(), 1)
        let scale = min(limit.map { $0 / width } ?? 1, maxScale)
        let isRotated = (info[kCGImagePropertyOrientation] as? Int ?? 1) != 1
        let decoded = if scale < 1 || isRotated {
            CGImageSourceCreateThumbnailAtIndex(source, 0, [
                kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceCreateThumbnailWithTransform: true,
                kCGImageSourceShouldCacheImmediately: true, kCGImageSourceThumbnailMaxPixelSize: max(width, height) * scale,
            ] as [CFString: Any] as CFDictionary)
        } else {
            CGImageSourceCreateImageAtIndex(source, 0, [kCGImageSourceShouldCacheImmediately: true] as CFDictionary)
        }
        guard var image = decoded else { throw notAnImageError }
        // `trim` deletes the oldest files first.
        try? FileManager.default.setAttributes([.modificationDate: Date.now], ofItemAtPath: path.path)
        let isAnimated = CGImageSourceGetCount(source) > 1
        if isAnimated { return try unwrapped(DecodedPage(image, pageSize: CGSize(width: image.width, height: image.height), animation: path, findsGaps: options.processing.detectsGaps)) }

        let analysis = options.processing.isEmpty() ? nil : analyze(image, options.processing)
        if let area = analysis?.cropRect { image = image.cropping(to: area.rect) ?? image }
        if let rows = analysis?.keptRows, !rows.isEmpty { image = keepingRows(image, rows) ?? image }
        if let levels = analysis?.levels { image = withLevels(image, levels) ?? image }
        if options.sharpensImage { image = sharpened(image) ?? image }
        let pageSize = CGSize(width: image.width, height: image.height)
        let halfWidth = image.width / 2
        switch options.region {
        case .whole: break
        case .left: image = image.cropping(to: CGRect(x: 0, y: 0, width: halfWidth, height: image.height)) ?? image
        case .right: image = image.cropping(to: CGRect(x: halfWidth, y: 0, width: image.width - halfWidth, height: image.height)) ?? image
        // parity: reader.rotate-side
        case .rotated, .rotatedLeft: image = rotated(image, toLeft: options.region == .rotatedLeft) ?? image
        case .stackedRightFirst, .stackedLeftFirst: image = stacked(image, isRightAbove: options.region == .stackedRightFirst) ?? image
        }
        return try unwrapped(DecodedPage(image, pageSize: pageSize, analysis: analysis, findsGaps: options.processing.detectsGaps, isReduced: scale < maxScale))
    }

    private nonisolated static func unwrapped(_ decodedPage: DecodedPage?) throws -> DecodedPage {
        guard let decodedPage else { throw notAnImageError }
        return decodedPage
    }

    /// Only reads the start of the file.
    @concurrent
    nonisolated static func imageSize(_ path: URL) async -> CGSize? {
        guard let source = CGImageSourceCreateWithURL(path as CFURL, nil),
              let info = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
              let width = info[kCGImagePropertyPixelWidth] as? CGFloat, let height = info[kCGImagePropertyPixelHeight] as? CGFloat else { return nil }
        let isRotated = (info[kCGImagePropertyOrientation] as? Int ?? 1) >= 5
        return isRotated ? CGSize(width: height, height: width) : CGSize(width: width, height: height)
    }

    @concurrent
    nonisolated static func downscaledImage(_ path: URL, _ pixels: Int) async throws -> UIImage {
        guard let source = CGImageSourceCreateWithURL(path as CFURL, nil) else { throw notAnImageError }
        try source.checkSize()
        guard let image = CGImageSourceCreateThumbnailAtIndex(source, 0, [
            kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceShouldCacheImmediately: true, kCGImageSourceThumbnailMaxPixelSize: pixels,
        ] as [CFString: Any] as CFDictionary) else { throw notAnImageError }
        return UIImage(cgImage: image)
    }

    nonisolated static func sharpened(_ image: CGImage) -> CGImage? {
        let input = CIImage(cgImage: image)
        let output = input.applyingFilter("CISharpenLuminance", parameters: [kCIInputSharpnessKey: 0.6]).cropped(to: input.extent)
        return displayContext.createCGImage(output, from: input.extent)
    }
    /// Shared, as creating a context takes longer than filtering a page.
    private nonisolated static let displayContext = CIContext(options: [.cacheIntermediates: false])
    /// Without color management, as the levels are computed from the raw values.
    private nonisolated static let rawContext = CIContext(options: [.cacheIntermediates: false, .workingColorSpace: NSNull()])

    // parity: reader.clean-scans, reader.dark-pages
    nonisolated static func withLevels(_ image: CGImage, _ levels: ColorLevels) -> CGImage? {
        // Negative if the colors are inverted.
        func range(_ i: Int) -> CGFloat {
            let range = levels.white[i] - levels.black[i]
            return abs(range) < 0.1 ? 0.1 : range
        }
        func row(_ i: Int) -> CIVector {
            let scale = 1 / range(i)
            return CIVector(x: i == 0 ? scale : 0, y: i == 1 ? scale : 0, z: i == 2 ? scale : 0, w: 0)
        }
        func bias(_ i: Int) -> CGFloat { -levels.black[i] / range(i) }
        let input = CIImage(cgImage: image)
        let output = input.applyingFilter("CIColorMatrix", parameters: [
            "inputRVector": row(0), "inputGVector": row(1), "inputBVector": row(2), "inputBiasVector": CIVector(x: bias(0), y: bias(1), z: bias(2), w: 0),
        ])
        return rawContext.createCGImage(output, from: input.extent)
    }

    /// The halves of a wide page, one below the other.
    nonisolated static func stacked(_ image: CGImage, isRightAbove: Bool) -> CGImage? {
        let (width, height) = (image.width / 2, image.height)
        guard let context = CGContext(data: nil, width: width, height: height * 2, bitsPerComponent: 8, bytesPerRow: 0,
                                      space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return nil }
        // The y axis of Core Graphics points up.
        for (y, isRight) in [(height, isRightAbove), (0, !isRightAbove)] {
            context.saveGState()
            context.clip(to: CGRect(x: 0, y: y, width: width, height: height))
            context.draw(image, in: CGRect(x: isRight ? width - image.width : 0, y: y, width: image.width, height: height))
            context.restoreGState()
        }
        return context.makeImage()
    }

    nonisolated static func rotated(_ image: CGImage, toLeft: Bool) -> CGImage? {
        guard let context = CGContext(data: nil, width: image.height, height: image.width, bitsPerComponent: 8, bytesPerRow: 0,
                                      space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return nil }
        // The y axis of Core Graphics points up.
        context.translateBy(x: toLeft ? CGFloat(image.height) : 0, y: toLeft ? 0 : CGFloat(image.width))
        context.rotate(by: toLeft ? .pi / 2 : -.pi / 2)
        context.draw(image, in: CGRect(x: 0, y: 0, width: image.width, height: image.height))
        return context.makeImage()
    }
}
