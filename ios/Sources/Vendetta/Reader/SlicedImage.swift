import SwiftUI
import UIKit
import VendettaCore

/// Draws a picture in slices.
final class SlicedImage: UIView {
    private var slices: [UIImageView] = []
    private var pixels: CGFloat = 0
    /// Changes with every picture, which ends the one that was moving.
    private var shown = 0

    func show(_ picture: Picture) {
        shown += 1
        isWhole = false
        slices.forEach { $0.removeFromSuperview() }
        pixels = picture.size.height
        slices = picture.slices.map(UIImageView.init(image:))
        slices.forEach(addSubview)
        setNeedsLayout()
        if let animation = picture.animation { play(animation) }
    }

    /// Plays a moving picture until this view is gone or shows another one.
    private func play(_ url: URL) {
        let mine = shown
        CGAnimateImageAtURLWithBlock(url as CFURL, nil) { [weak self] _, image, stop in
            MainActor.assumeIsolated {
                guard let self, self.shown == mine, let first = self.slices.first else { return stop.pointee = true }
                // Every frame is the whole picture, so one view shows all of it.
                self.slices.dropFirst().forEach { $0.removeFromSuperview() }
                self.slices = [first]
                self.isWhole = true
                first.image = UIImage(cgImage: image)
            }
        }
    }
    private var isWhole = false { didSet { if isWhole != oldValue { setNeedsLayout() } } }

    override func layoutSubviews() {
        super.layoutSubviews()
        guard pixels > 0 else { return }
        if isWhole { slices.first?.frame = bounds; return }
        let scale = traitCollection.displayScale
        // On whole pixels, or a thin line shows between slices.
        func edge(_ slice: Int) -> CGFloat { (bounds.height * min(CGFloat(slice * Picture.sliceHeight) / pixels, 1) * scale).rounded() / scale }
        for (i, slice) in slices.enumerated() {
            slice.frame = CGRect(x: 0, y: edge(i), width: bounds.width, height: edge(i + 1) - edge(i))
        }
    }
}
