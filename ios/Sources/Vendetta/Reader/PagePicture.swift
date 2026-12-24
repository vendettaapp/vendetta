import UIKit
import VendettaCore

/// What is done to a picture before it is drawn.
nonisolated struct Treatment: Hashable {
    var part = LeafPart.whole
    var crops = false
    var sharpens = false
    var fullSize = false
    /// Shortens stretches with nothing in them.
    var cuts = false
    var findsPaper = false
    /// To tell pictures of the same page apart.
    var name: String { "\(part)" + [crops, sharpens, fullSize, cuts, findsPaper].map { $0 ? "1" : "0" }.joined() }
}

nonisolated final class Picture: Sendable {
    /// From top to bottom, because the GPU can't take a webtoon strip in one piece.
    /// Each is ready to draw as it is. Otherwise the main thread would have to convert it in the middle of a scroll.
    let slices: [UIImage]
    let size: CGSize
    /// Of the whole page, even when this is only half of it.
    let page: CGSize
    /// Set when it moves.
    let animation: URL?
    /// What it has around its edge, when that was asked for.
    let paper: UIColor?
    static let sliceHeight = 1024
    var bytes: Int { Int(size.width * size.height) * 4 }

    init?(_ image: CGImage, page: CGSize, animation: URL?, paper: UIColor?) {
        (self.page, self.animation, self.paper) = (page, animation, paper)
        size = CGSize(width: image.width, height: image.height)
        guard let space = CGColorSpace(name: CGColorSpace.sRGB) else { return nil }
        // One after the other, because drawing all of it first would take the memory twice.
        var slices: [UIImage] = []
        for top in stride(from: 0, to: image.height, by: Self.sliceHeight) {
            let height = min(Self.sliceHeight, image.height - top)
            let slice = autoreleasepool { () -> UIImage? in
                guard let context = CGContext(data: nil, width: image.width, height: height, bitsPerComponent: 8, bytesPerRow: 0, space: space,
                                              bitmapInfo: CGImageAlphaInfo.noneSkipFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue) else { return nil }
                // Paper, for pictures that leave it out.
                context.setFillColor(gray: 1, alpha: 1)
                context.fill(CGRect(x: 0, y: 0, width: image.width, height: height))
                // Rows count from the bottom here.
                context.draw(image, in: CGRect(x: 0, y: height + top - image.height, width: image.width, height: image.height))
                return context.makeImage().map { UIImage(cgImage: $0) }.map { $0.preparingForDisplay() ?? $0 }
            }
            guard let slice else { return nil }
            slices.append(slice)
        }
        self.slices = slices
    }
}
