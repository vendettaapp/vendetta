import SwiftUI
import UIKit
import VendettaCore

/// Starts with the small copy, which is often there already.
struct ZoomableImage: View {
    let cover: SeriesCover
    @State private var image: UIImage?
    @State private var failed = false

    var body: some View {
        ZoomView(image: image)
            .overlay {
                if image == nil {
                    if failed { Image(systemName: "book.closed").font(.largeTitle).muted() } else { ProgressView().tint(.white) }
                }
            }
            .accessibilityElement()
            .accessibilityAddTraits(.isImage)
            .accessibilityLabel(cover.label ?? T.covers.cover)
            .task(id: cover.image) {
                if let small = cover.thumbnail.flatMap(URL.init(string:)) {
                    if let found = try? await ImageLoader.shared.image(small, pixels: 800), image == nil { image = found }
                }
                guard let large = URL(string: cover.image) else { return failed = true }
                do { image = try await ImageLoader.shared.image(large, pixels: 2800) } catch { failed = !error.isCancellation }
            }
    }
}

/// Another image takes the place of the last one, at the same zoom.
struct ZoomView: UIViewRepresentable {
    let image: UIImage?
    func makeUIView(context: Context) -> ZoomScrollView { ZoomScrollView() }
    func updateUIView(_ view: ZoomScrollView, context: Context) { view.show(image) }

    final class ZoomScrollView: UIScrollView, UIScrollViewDelegate {
        private let imageView = UIImageView()
        private var laidOutSize = CGSize.zero

        init() {
            super.init(frame: .zero)
            (minimumZoomScale, maximumZoomScale) = (1, 4)
            (showsVerticalScrollIndicator, showsHorizontalScrollIndicator) = (false, false)
            contentInsetAdjustmentBehavior = .never
            isDirectionalLockEnabled = true
            delegate = self
            imageView.contentMode = .scaleAspectFit
            addSubview(imageView)
            let tap = UITapGestureRecognizer(target: self, action: #selector(toggle))
            tap.numberOfTapsRequired = 2
            addGestureRecognizer(tap)
        }
        @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

        func show(_ image: UIImage?) { if imageView.image !== image { imageView.image = image } }
        override func layoutSubviews() {
            super.layoutSubviews()
            guard laidOutSize != bounds.size else { return }
            laidOutSize = bounds.size
            zoomScale = 1
            imageView.frame = CGRect(origin: .zero, size: bounds.size)
            contentSize = bounds.size
        }
        func viewForZooming(in scrollView: UIScrollView) -> UIView? { imageView }
        @objc private func toggle(_ tap: UITapGestureRecognizer) {
            guard zoomScale == 1 else { return setZoomScale(1, animated: true) }
            let (at, size) = (tap.location(in: imageView), CGSize(width: bounds.width / 2.5, height: bounds.height / 2.5))
            zoom(to: CGRect(x: at.x - size.width / 2, y: at.y - size.height / 2, width: size.width, height: size.height), animated: true)
        }
    }
}
