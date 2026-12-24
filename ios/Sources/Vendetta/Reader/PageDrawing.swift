import CoreImage
import ImageIO
import UIKit
import VendettaCore

/// Pictures out of files, away from the main thread.
extension PageStore {
    @concurrent
    nonisolated static func look(_ path: URL) async -> PageLook? {
        guard let image = try? await shrink(path, 1024).cgImage else { return nil }
        let (width, height) = (17, 16)
        var pixels = [UInt8](repeating: 0, count: width * height)
        let isDrawn = pixels.withUnsafeMutableBytes { buffer in
            guard let context = CGContext(data: buffer.baseAddress, width: width, height: height, bitsPerComponent: 8, bytesPerRow: width,
                                          space: CGColorSpaceCreateDeviceGray(), bitmapInfo: CGImageAlphaInfo.none.rawValue) else { return false }
            let whole = CGRect(x: 0, y: 0, width: width, height: height)
            context.setFillColor(gray: 1, alpha: 1)
            context.fill(whole)
            context.interpolationQuality = .high
            context.draw(image, in: whole)
            return true
        }
        return isDrawn ? pageLook(grey: Data(pixels), aspect: Double(image.width) / Double(max(image.height, 1))) : nil
    }

    @concurrent
    nonisolated static func cover(_ path: URL, _ middle: Double) async throws -> Data {
        guard let source = CGImageSourceCreateWithURL(path as CFURL, nil),
              let about = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
              var width = about[kCGImagePropertyPixelWidth] as? CGFloat, var height = about[kCGImagePropertyPixelHeight] as? CGFloat, width > 0 else { throw notAPicture }
        // Turned on its side by the camera or scanner.
        if let turn = about[kCGImagePropertyOrientation] as? Int, turn >= 5 { swap(&width, &height) }
        let options: [CFString: Any] = [
            kCGImageSourceCreateThumbnailFromImageAlways: true,
            kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceThumbnailMaxPixelSize: max(width, height) * min(1000 / width, 1),
        ]
        guard var image = CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary) else { throw notAPicture }
        if image.height > image.width * 2 {
            let part = image.width * 3 / 2
            let top = min(max(Int(Double(image.height) * middle) - part / 2, 0), image.height - part)
            image = image.cropping(to: CGRect(x: 0, y: top, width: image.width, height: part)) ?? image
        }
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
    nonisolated static func piece(_ path: URL, _ middle: Double) async throws -> UIImage {
        let whole = try await shrink(path, 20_000)
        guard let image = whole.cgImage, image.height > image.width * 5 / 2 else { return whole }
        let part = image.width * 9 / 4
        let top = min(max(Int(Double(image.height) * middle) - part / 2, 0), image.height - part)
        return image.cropping(to: CGRect(x: 0, y: top, width: image.width, height: part)).map { UIImage(cgImage: $0) } ?? whole
    }

    /// More than this can't be seen, even zoomed in a little.
    static var widest: CGFloat {
        let screen = UIScreen.main.nativeBounds.size
        return min(screen.width, screen.height) * 1.5
    }

    /// A webtoon chapter can be one picture, and four bytes for each of its pixels are more than iOS lets an app have. 128 MB of them at most.
    nonisolated private static let most: CGFloat = (ProcessInfo.processInfo.physicalMemory < 3_500_000_000 ? 16 : 32) * 1024 * 1024

    nonisolated static var notAPicture: CoreError { .Plugin(reason: T.downloads.theSourceSentSomethingThat) }
    @concurrent
    nonisolated static func draw(_ path: URL, _ treatment: Treatment, widest: CGFloat?) async throws -> Picture {
        guard let source = CGImageSourceCreateWithURL(path as CFURL, nil),
              let info = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
              let width = info[kCGImagePropertyPixelWidth] as? CGFloat, let height = info[kCGImagePropertyPixelHeight] as? CGFloat
        else { throw notAPicture }
        try Task.checkCancellation()
        // Pages of a spread are each as wide as the screen.
        let limit = widest.map { width > height ? $0 * 2 : $0 }
        let scale = min(limit.map { $0 / width } ?? 1, (most / max(width * height, 1)).squareRoot(), 1)
        let isTurned = (info[kCGImagePropertyOrientation] as? Int ?? 1) != 1
        let decoded = if scale < 1 || isTurned {
            CGImageSourceCreateThumbnailAtIndex(source, 0, [
                kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceCreateThumbnailWithTransform: true,
                kCGImageSourceShouldCacheImmediately: true, kCGImageSourceThumbnailMaxPixelSize: max(width, height) * scale,
            ] as [CFString: Any] as CFDictionary)
        } else {
            CGImageSourceCreateImageAtIndex(source, 0, [kCGImageSourceShouldCacheImmediately: true] as CFDictionary)
        }
        guard var image = decoded else { throw notAPicture }
        // Used pages stay longest.
        try? FileManager.default.setAttributes([.modificationDate: Date.now], ofItemAtPath: path.path)
        let moves = CGImageSourceGetCount(source) > 1
        if moves { return try finished(image, page: CGSize(width: image.width, height: image.height), animation: path, paper: nil) }

        if treatment.crops, let inside = inside(image), let cropped = image.cropping(to: inside) { image = cropped }
        if treatment.cuts { image = shortened(image) ?? image }
        let paper = treatment.findsPaper ? paper(image) : nil
        if treatment.sharpens { image = sharpened(image) ?? image }
        let page = CGSize(width: image.width, height: image.height)
        let half = image.width / 2
        switch treatment.part {
        case .whole: break
        case .left: image = image.cropping(to: CGRect(x: 0, y: 0, width: half, height: image.height)) ?? image
        case .right: image = image.cropping(to: CGRect(x: half, y: 0, width: image.width - half, height: image.height)) ?? image
        case .rotated: image = rotated(image) ?? image
        }
        return try finished(image, page: page, animation: nil, paper: paper)
    }

    nonisolated static func finished(_ image: CGImage, page: CGSize, animation: URL?, paper: UIColor?) throws -> Picture {
        guard let picture = Picture(image, page: page, animation: animation, paper: paper) else { throw notAPicture }
        return picture
    }

    /// Only reads the start of the file.
    @concurrent
    nonisolated static func size(_ path: URL) async -> CGSize? {
        guard let source = CGImageSourceCreateWithURL(path as CFURL, nil),
              let info = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
              let width = info[kCGImagePropertyPixelWidth] as? CGFloat, let height = info[kCGImagePropertyPixelHeight] as? CGFloat else { return nil }
        let isTurned = (info[kCGImagePropertyOrientation] as? Int ?? 1) >= 5
        return isTurned ? CGSize(width: height, height: width) : CGSize(width: width, height: height)
    }

    @concurrent
    nonisolated static func shrink(_ path: URL, _ pixels: Int) async throws -> UIImage {
        guard let source = CGImageSourceCreateWithURL(path as CFURL, nil),
              let image = CGImageSourceCreateThumbnailAtIndex(source, 0, [
                  kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceCreateThumbnailWithTransform: true,
                  kCGImageSourceShouldCacheImmediately: true, kCGImageSourceThumbnailMaxPixelSize: pixels,
              ] as [CFString: Any] as CFDictionary)
        else { throw notAPicture }
        return UIImage(cgImage: image)
    }

    nonisolated static func sharpened(_ image: CGImage) -> CGImage? {
        let input = CIImage(cgImage: image)
        let output = input.applyingFilter("CISharpenLuminance", parameters: [kCIInputSharpnessKey: 0.6]).cropped(to: input.extent)
        return CIContext(options: [.cacheIntermediates: false]).createCGImage(output, from: input.extent)
    }

    nonisolated static func rotated(_ image: CGImage) -> CGImage? {
        guard let context = CGContext(data: nil, width: image.height, height: image.width, bitsPerComponent: 8, bytesPerRow: 0,
                                      space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return nil }
        context.translateBy(x: 0, y: CGFloat(image.width))
        context.rotate(by: -.pi / 2)
        context.draw(image, in: CGRect(x: 0, y: 0, width: image.width, height: image.height))
        return context.makeImage()
    }
}
