import SwiftUI
import UIKit
import VendettaCore

/// Analyzes a page with the core, which works on small copies, and crops the image.
extension PageLoader {
    // parity: reader.backdrop-page
    /// Finds the edges, levels, gaps and panels of a page.
    nonisolated static func analyze(_ image: CGImage, _ processing: PageProcessing) -> PageAnalysis? {
        guard let copy = grayscaleCopy(image, maxWidth: CGFloat(processing.analysisWidth())) else { return nil }
        return analyzePage(copy: copy, colors: processing.needsColors() ? colorSample(image) : Data(), processing: processing)
    }

    /// The colors of a small copy, with 4 bytes per pixel.
    private nonisolated static func colorSample(_ image: CGImage) -> Data {
        let side = 64
        var pixels = [UInt8](repeating: 255, count: side * side * 4)
        let isDrawn = pixels.withUnsafeMutableBytes { buffer in
            guard let space = CGColorSpace(name: CGColorSpace.sRGB),
                  let context = CGContext(data: buffer.baseAddress, width: side, height: side, bitsPerComponent: 8, bytesPerRow: side * 4,
                                          space: space, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue) else { return false }
            context.interpolationQuality = .low
            context.draw(image, in: CGRect(x: 0, y: 0, width: side, height: side))
            return true
        }
        return isDrawn ? Data(pixels) : Data()
    }

    /// A small copy, large enough to find edges. Pass `originalSize` if `image` was already scaled down.
    nonisolated static func grayscaleCopy(_ image: CGImage, originalSize: (width: Int, height: Int)? = nil, maxWidth: CGFloat = 400) -> GrayscaleImage? {
        let scale = min(maxWidth / CGFloat(image.width), 1)
        let (width, height) = (Int(CGFloat(image.width) * scale), Int(CGFloat(image.height) * scale))
        guard width > 20, height > 20 else { return nil }
        var pixels = [UInt8](repeating: 0, count: width * height)
        let isDrawn = pixels.withUnsafeMutableBytes { buffer in
            guard let context = CGContext(data: buffer.baseAddress, width: width, height: height, bitsPerComponent: 8, bytesPerRow: width,
                                          space: CGColorSpaceCreateDeviceGray(), bitmapInfo: CGImageAlphaInfo.none.rawValue) else { return false }
            // Transparent pixels count as white.
            context.setFillColor(gray: 1, alpha: 1)
            context.fill(CGRect(x: 0, y: 0, width: width, height: height))
            context.draw(image, in: CGRect(x: 0, y: 0, width: width, height: height))
            return true
        }
        return isDrawn ? GrayscaleImage(pixels: Data(pixels), width: UInt32(width), originalWidth: UInt32(originalSize?.width ?? image.width), originalHeight: UInt32(originalSize?.height ?? image.height)) : nil
    }

    // parity: reader.cut-gaps
    /// The page with only these rows, which leaves out long gaps.
    nonisolated static func keepingRows(_ image: CGImage, _ rows: [RowRange]) -> CGImage? {
        let ranges = rows.map { Int($0.start)..<Int($0.end) }
        let totalHeight = ranges.reduce(0) { $0 + $1.count }
        guard totalHeight > 0, let space = CGColorSpace(name: CGColorSpace.sRGB),
              let context = CGContext(data: nil, width: image.width, height: totalHeight, bitsPerComponent: 8, bytesPerRow: 0, space: space,
                                      bitmapInfo: CGImageAlphaInfo.noneSkipFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue) else { return nil }
        context.setFillColor(gray: 1, alpha: 1)
        context.fill(CGRect(x: 0, y: 0, width: image.width, height: totalHeight))
        var bottom = totalHeight
        for range in ranges {
            bottom -= range.count
            guard let cropped = image.cropping(to: CGRect(x: 0, y: range.lowerBound, width: image.width, height: range.count)) else { return nil }
            context.draw(cropped, in: CGRect(x: 0, y: bottom, width: image.width, height: range.count))
        }
        return context.makeImage()
    }
}

extension PixelRect {
    nonisolated var rect: CGRect { CGRect(x: Int(x), y: Int(y), width: Int(width), height: Int(height)) }
}
