import SwiftUI
import VendettaCore

/// Fills its frame with a picture from the network.
struct RemoteImage: View {
    let url: URL?
    /// Longest side, in points.
    let size: CGFloat
    /// Stands in for a picture that isn't there.
    let icon: String
    /// One that is here already, until this one is.
    let placeholder: URL?
    /// Over something else, which shows until then.
    let isClear: Bool
    /// Of a series for adults only, which the user may want to have blurred.
    let isMature: Bool
    @State private var image: UIImage?
    @State private var failed = false
    @Environment(\.displayScale) private var scale
    @Environment(\.redactionReasons) private var reasons
    @Environment(\.palette) private var palette

    init(_ url: String?, size: CGFloat, icon: String = "book.closed", placeholder: String? = nil, isClear: Bool = false, isMature: Bool = false) {
        self.url = url.flatMap(URL.init(string:))
        self.icon = icon
        self.size = size
        self.placeholder = placeholder.flatMap(URL.init(string:))
        self.isClear = isClear
        self.isMature = isMature
    }

    var body: some View {
        // parity: settings.blur
        let isBlurred = isMature && AppSettings.shared.blursMature
        let pixels = isBlurred ? 40 : Int(size * scale)
        let shown = image ?? url.flatMap { ImageLoader.cachedImage($0, pixels: pixels) } ?? placeholder.flatMap { ImageLoader.cachedImage($0, pixels: pixels) }
        (isClear ? .clear : palette.fill)
            .overlay {
                if let shown {
                    Image(uiImage: shown).resizable().scaledToFill().blur(radius: isBlurred ? size * 0.07 : 0, opaque: true)
                } else if failed || url == nil, !isClear, !reasons.contains(.placeholder) {
                    Image(systemName: icon).font(size < 34 ? .footnote : .title3).foregroundStyle(palette.muted)
                }
            }
            .clipped()
            .task(id: ImageRequest(url: url, pixels: pixels)) {
                // Another view may have finished loading it after this one was drawn, so always store the result.
                image = url.flatMap { ImageLoader.cachedImage($0, pixels: pixels) }
                failed = false
                guard let url, image == nil else { return }
                do {
                    let loaded = try await ImageLoader.shared.image(url, pixels: pixels)
                    withAnimation(.easeOut(duration: 0.15)) { image = loaded }
                } catch {
                    failed = !error.isCancellation
                }
            }
            .accessibilityHidden(true)
    }

    private struct ImageRequest: Equatable {
        let url: URL?
        let pixels: Int
    }
}
