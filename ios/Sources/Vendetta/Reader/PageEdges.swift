import SwiftUI
import UIKit
import VendettaCore

/// What a page has around it and between its panels. The core finds it in a small copy, this cuts the picture.
extension PageStore {
    // parity: reader.backdrop-page
    /// The colour along the edges.
    nonisolated static func paper(_ image: CGImage) -> UIColor? {
        let side = 24
        var pixels = [UInt8](repeating: 0, count: side * side * 4)
        let isDrawn = pixels.withUnsafeMutableBytes { buffer in
            guard let space = CGColorSpace(name: CGColorSpace.sRGB),
                  let context = CGContext(data: buffer.baseAddress, width: side, height: side, bitsPerComponent: 8, bytesPerRow: side * 4,
                                          space: space, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue) else { return false }
            context.setFillColor(gray: 1, alpha: 1)
            context.fill(CGRect(x: 0, y: 0, width: side, height: side))
            context.interpolationQuality = .low
            context.draw(image, in: CGRect(x: 0, y: 0, width: side, height: side))
            return true
        }
        guard isDrawn else { return nil }
        return paperColor(pixels: Data(pixels)).flatMap(Color.init(hex:)).map { UIColor($0) }
    }

    /// Small, but enough to find edges.
    nonisolated private static func copy(_ image: CGImage) -> PageCopy? {
        let scale = min(400 / CGFloat(image.width), 1)
        let (width, height) = (Int(CGFloat(image.width) * scale), Int(CGFloat(image.height) * scale))
        guard width > 20, height > 20 else { return nil }
        var pixels = [UInt8](repeating: 0, count: width * height)
        let isDrawn = pixels.withUnsafeMutableBytes { buffer in
            guard let context = CGContext(data: buffer.baseAddress, width: width, height: height, bitsPerComponent: 8, bytesPerRow: width,
                                          space: CGColorSpaceCreateDeviceGray(), bitmapInfo: CGImageAlphaInfo.none.rawValue) else { return false }
            // What shows through counts as paper.
            context.setFillColor(gray: 1, alpha: 1)
            context.fill(CGRect(x: 0, y: 0, width: width, height: height))
            context.draw(image, in: CGRect(x: 0, y: 0, width: width, height: height))
            return true
        }
        return isDrawn ? PageCopy(shades: Data(pixels), width: UInt32(width), fullWidth: UInt32(image.width), fullHeight: UInt32(image.height)) : nil
    }

    // parity: reader.cut-gaps
    /// The picture without its long empty stretches. Nil when there are none.
    nonisolated static func shortened(_ image: CGImage) -> CGImage? {
        guard let parts = copy(image).map({ pageWithoutGaps(copy: $0).map { Int($0.start)..<Int($0.end) } }) else { return nil }
        let total = parts.reduce(0) { $0 + $1.count }
        guard total > 0, let space = CGColorSpace(name: CGColorSpace.sRGB),
              let context = CGContext(data: nil, width: image.width, height: total, bitsPerComponent: 8, bytesPerRow: 0, space: space,
                                      bitmapInfo: CGImageAlphaInfo.noneSkipFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue) else { return nil }
        context.setFillColor(gray: 1, alpha: 1)
        context.fill(CGRect(x: 0, y: 0, width: image.width, height: total))
        var bottom = total
        for part in parts {
            bottom -= part.count
            guard let piece = image.cropping(to: CGRect(x: 0, y: part.lowerBound, width: image.width, height: part.count)) else { return nil }
            context.draw(piece, in: CGRect(x: 0, y: bottom, width: image.width, height: part.count))
        }
        return context.makeImage()
    }

    /// The picture without the plain border around it. Nil when there is none worth cutting.
    nonisolated static func inside(_ image: CGImage) -> CGRect? {
        copy(image).flatMap { pageWithoutBorder(copy: $0) }.map { CGRect(x: Int($0.x), y: Int($0.y), width: Int($0.width), height: Int($0.height)) }
    }
}
