import SwiftUI
import VendettaCore

/// How a page is decoded and processed.
nonisolated struct RenderOptions: Hashable {
    var region = PageRegion.whole
    var processing = PageProcessing(crops: false, cropsSidesOnly: false, cropStrength: .medium, margins: nil, matchesChapter: false, shortensGaps: false, whitensPaper: false, darkensPaper: false, detectsPaperColor: false, detectsGaps: false, detectsPanels: false, isRightToLeft: false)
    var sharpensImage = false
    var fullSize = false
    /// The index of the page next to it, if both are cropped alike.
    var neighbor: UInt32?
    /// Part of the cache key.
    var name: String {
        let margins = processing.margins.map { "\($0.left).\($0.top).\($0.right).\($0.bottom)" } ?? ""
        return "\(region)\(processing.cropStrength)\(margins)\(neighbor.map { "n\($0)" } ?? "")" + [processing.matchesChapter, processing.crops, processing.cropsSidesOnly, processing.shortensGaps, processing.whitensPaper, processing.darkensPaper, processing.detectsPaperColor, processing.detectsGaps, processing.detectsPanels, processing.isRightToLeft, sharpensImage, fullSize].map { $0 ? "1" : "0" }.joined()
    }
}

nonisolated final class DecodedPage: Sendable {
    /// From top to bottom. A long strip is too tall for a single texture.
    /// Each slice has the format of the screen. Otherwise the main thread would convert it while scrolling.
    let slices: [UIImage]
    let size: CGSize
    /// The size of the whole page, even if this is only a region of it.
    let pageSize: CGSize
    /// Only for animated images.
    let animation: URL?
    /// The color at the edges, if it was requested.
    let paperColor: UIColor?
    /// The empty rows between panels. Nil if they weren't requested.
    let gaps: [PageGap]?
    /// In reading order, for the whole page.
    let panels: [PagePanel]
    /// The file has a higher resolution, which is visible when zoomed in.
    let isReduced: Bool
    static let sliceHeight = 1024
    var bytes: Int { Int(size.width * size.height) * 4 }

    init?(_ image: CGImage, pageSize: CGSize, animation: URL? = nil, analysis: PageAnalysis? = nil, findsGaps: Bool = false, isReduced: Bool = false) {
        self.isReduced = isReduced
        (self.pageSize, self.animation) = (pageSize, animation)
        paperColor = analysis?.paperColor.flatMap(Color.init(hex:)).map { UIColor($0) }
        gaps = findsGaps ? analysis?.gaps ?? [] : nil
        panels = analysis?.panels ?? []
        size = CGSize(width: image.width, height: image.height)
        guard let space = CGColorSpace(name: CGColorSpace.sRGB) else { return nil }
        // Drawn one by one, as drawing the whole image first would need twice the memory.
        var slices: [UIImage] = []
        for top in stride(from: 0, to: image.height, by: Self.sliceHeight) {
            let height = min(Self.sliceHeight, image.height - top)
            let slice = autoreleasepool { () -> UIImage? in
                guard let context = CGContext(data: nil, width: image.width, height: height, bitsPerComponent: 8, bytesPerRow: 0, space: space,
                                              bitmapInfo: CGImageAlphaInfo.noneSkipFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue) else { return nil }
                // The background of transparent images.
                context.setFillColor(gray: 1, alpha: 1)
                context.fill(CGRect(x: 0, y: 0, width: image.width, height: height))
                // The y axis of Core Graphics points up.
                context.draw(image, in: CGRect(x: 0, y: height + top - image.height, width: image.width, height: image.height))
                return context.makeImage().map { UIImage(cgImage: $0) }.map { $0.preparingForDisplay() ?? $0 }
            }
            guard let slice else { return nil }
            slices.append(slice)
        }
        self.slices = slices
    }
}
