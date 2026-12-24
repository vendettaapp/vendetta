import SwiftUI
import VendettaCore

/// Icons that came with trackers. They stay the same until one is added or updated, so their files are read once.
enum IconFiles {
    private static var images: [String: UIImage] = [:]
    private static var small: [String: UIImage] = [:]

    static func image(_ path: String) -> UIImage? {
        if let known = images[path] { return known }
        let image = UIImage(contentsOfFile: path).map { $0.preparingForDisplay() ?? $0 }
        images[path] = image
        return image
    }
    /// Menus draw pictures at their own size.
    static func forMenu(_ path: String) -> UIImage? {
        if let known = small[path] { return known }
        guard let image = image(path) else { return nil }
        let frame = CGRect(x: 0, y: 0, width: 24, height: 24)
        let icon = UIGraphicsImageRenderer(size: frame.size).image { _ in
            UIBezierPath(roundedRect: frame, cornerRadius: 6).addClip()
            image.draw(in: frame)
        }.withRenderingMode(.alwaysOriginal)
        small[path] = icon
        return icon
    }
    static func forget() { (images, small) = ([:], [:]) }
}

struct MenuIcon: View {
    let path: String?
    var symbol = "books.vertical.fill"

    var body: some View {
        if let image = path.flatMap(IconFiles.forMenu) { Image(uiImage: image) } else { Image(systemName: symbol) }
    }
}

struct TrackerIcon: View {
    let path: String?
    let size: CGFloat

    var body: some View {
        Group {
            if let image = path.flatMap(IconFiles.image) {
                Image(uiImage: image).resizable().scaledToFit()
            } else {
                Image(systemName: "books.vertical.fill").resizable().scaledToFit().padding(size / 5)
            }
        }
        .frame(width: size, height: size)
        .clipShape(.rect(cornerRadius: size * 0.24, style: .continuous))
    }
}
