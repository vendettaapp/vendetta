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
                    if failed { Image(systemName: "book.closed").font(.largeTitle).foregroundStyle(.secondary) } else { ProgressView().tint(.white) }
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

private struct ZoomView: UIViewRepresentable {
    let image: UIImage?
    func makeUIView(context: Context) -> Zoom { Zoom() }
    func updateUIView(_ view: Zoom, context: Context) { view.show(image) }

    final class Zoom: UIScrollView, UIScrollViewDelegate {
        private let picture = UIImageView()
        private var laidOut = CGSize.zero

        init() {
            super.init(frame: .zero)
            (minimumZoomScale, maximumZoomScale) = (1, 4)
            (showsVerticalScrollIndicator, showsHorizontalScrollIndicator) = (false, false)
            contentInsetAdjustmentBehavior = .never
            delegate = self
            picture.contentMode = .scaleAspectFit
            addSubview(picture)
            let tap = UITapGestureRecognizer(target: self, action: #selector(toggle))
            tap.numberOfTapsRequired = 2
            addGestureRecognizer(tap)
        }
        @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

        func show(_ image: UIImage?) { if picture.image !== image { picture.image = image } }
        override func layoutSubviews() {
            super.layoutSubviews()
            guard laidOut != bounds.size else { return }
            laidOut = bounds.size
            zoomScale = 1
            picture.frame = CGRect(origin: .zero, size: bounds.size)
            contentSize = bounds.size
        }
        func viewForZooming(in scrollView: UIScrollView) -> UIView? { picture }
        @objc private func toggle(_ tap: UITapGestureRecognizer) {
            guard zoomScale == 1 else { return setZoomScale(1, animated: true) }
            let (at, size) = (tap.location(in: picture), CGSize(width: bounds.width / 2.5, height: bounds.height / 2.5))
            zoom(to: CGRect(x: at.x - size.width / 2, y: at.y - size.height / 2, width: size.width, height: size.height), animated: true)
        }
    }
}
