import SwiftUI
import UIKit
import VendettaCore

/// Shows a decoded page as slices, as a long strip is too tall for a single texture.
final class SlicedImageView: UIView {
    private var slices: [UIImage] = []
    private var sliceViews: [UIImageView] = []
    private var pixelSize = CGSize.zero
    /// Covers the slices with the whole page in the size of the screen, so that it isn't shrunk again in every frame.
    private let shrunkView = UIImageView()
    private var shrunkSize = CGSize.zero
    private var shrinkTask: Task<Void, Never>?
    /// The scale at which this view is shown.
    var zoom: CGFloat = 1 { didSet { if zoom != oldValue { setNeedsLayout() } } }
    /// Whether a pinch or the magnifier enlarges this view at the moment.
    var isMagnified = false { didSet { if isMagnified != oldValue { setNeedsLayout() } } }
    /// Counts the calls of `show`. An animation ends when it changes.
    private var showCount = 0
    private var isAnimated = false { didSet { if isAnimated != oldValue { setNeedsLayout() } } }

    deinit { shrinkTask?.cancel() }

    func show(_ decodedPage: DecodedPage) {
        showCount += 1
        isAnimated = false
        (slices, pixelSize) = (decodedPage.slices, decodedPage.size)
        sliceViews.forEach { $0.removeFromSuperview() }
        sliceViews = slices.map { UIImageView(image: $0) }
        sliceViews.forEach(addSubview)
        addSubview(shrunkView)
        dropShrunkImage()
        setNeedsLayout()
        if let animation = decodedPage.animation { play(animation) }
    }

    /// Plays an animated image until the view is removed or shows another page.
    private func play(_ url: URL) {
        let count = showCount
        CGAnimateImageAtURLWithBlock(url as CFURL, nil) { [weak self] _, image, stop in
            MainActor.assumeIsolated {
                guard let self, self.showCount == count, let first = self.sliceViews.first else { return stop.pointee = true }
                // A frame is a whole image, so a single view shows it.
                self.sliceViews.dropFirst().forEach { $0.removeFromSuperview() }
                self.sliceViews = [first]
                self.isAnimated = true
                first.image = UIImage(cgImage: image)
            }
        }
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        guard pixelSize.height > 0, bounds.width > 0 else { return }
        if isAnimated {
            sliceViews.first?.frame = bounds
            return dropShrunkImage()
        }
        let scale = traitCollection.displayScale
        let size = CGSize(width: (bounds.width * scale).rounded(), height: (bounds.height * scale).rounded())
        for (view, rows) in zip(sliceViews, Self.sliceRows(count: slices.count, pageHeight: pixelSize.height, height: size.height)) {
            view.frame = CGRect(x: 0, y: rows.lowerBound / scale, width: bounds.width, height: (rows.upperBound - rows.lowerBound) / scale)
        }
        shrunkView.frame = CGRect(origin: .zero, size: CGSize(width: size.width / scale, height: size.height / scale))
        if !isEnlarged, size != shrunkSize { shrink(to: size) }
        showSharpestImage()
    }

    /// The rows of each slice when the page has this `height`. Rounded to whole pixels. Otherwise a thin line would be visible between slices.
    private nonisolated static func sliceRows(count: Int, pageHeight: CGFloat, height: CGFloat) -> [Range<CGFloat>] {
        func edge(_ slice: Int) -> CGFloat { (height * min(CGFloat(slice * DecodedPage.sliceHeight) / pageHeight, 1)).rounded() }
        return (0..<count).map { edge($0)..<edge($0 + 1) }
    }

    private var isEnlarged: Bool { zoom > 1.01 || isMagnified }
    private func showSharpestImage() {
        shrunkView.isHidden = isEnlarged || shrunkView.image == nil
        sliceViews.forEach { $0.isHidden = !shrunkView.isHidden }
    }

    private func dropShrunkImage() {
        shrinkTask?.cancel()
        (shrunkView.image, shrunkSize) = (nil, .zero)
        showSharpestImage()
    }
    // parity: reader.even-grays
    private func shrink(to size: CGSize) {
        dropShrunkImage()
        shrunkSize = size
        guard shouldDrawAhead(imageWidth: pixelSize.width, width: size.width, height: size.height) else { return }
        shrinkTask = Task { [weak self, slices, pixelSize] in
            // The size can change in every frame, such as while the screen turns.
            guard (try? await Task.sleep(for: .milliseconds(50))) != nil else { return }
            let image = await Self.shrunk(slices, pageHeight: pixelSize.height, to: size)
            guard let self, !Task.isCancelled else { return }
            shrunkView.image = image
            showSharpestImage()
        }
    }
    /// Unlike the screen, this mixes all pixels of the image. Skipped pixels would give dotted grays a wavy pattern.
    @concurrent
    private nonisolated static func shrunk(_ slices: [UIImage], pageHeight: CGFloat, to size: CGSize) async -> UIImage {
        let format = UIGraphicsImageRendererFormat()
        (format.scale, format.opaque, format.preferredRange) = (1, true, .standard)
        let image = UIGraphicsImageRenderer(size: size, format: format).image { context in
            context.cgContext.interpolationQuality = .high
            for (slice, rows) in zip(slices, sliceRows(count: slices.count, pageHeight: pageHeight, height: size.height)) {
                slice.draw(in: CGRect(x: 0, y: rows.lowerBound, width: size.width, height: rows.upperBound - rows.lowerBound))
            }
        }
        return image.preparingForDisplay() ?? image
    }
}
