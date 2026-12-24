import Foundation
import VendettaCore

/// One page of a chapter, as the source sent it.
// parity: reader.crop, reader.picture
final class ReaderPage: Hashable, Identifiable {
    let chapter: String
    /// From 0, among those that show.
    fileprivate(set) var index: Int
    /// From 0, as the source sent them. What is remembered goes by this.
    let place: Int
    /// It was compared with the hidden pages.
    var isChecked = false
    let url: URL?
    /// Its name on disk. Addresses change with every visit, and some servers reuse them for other chapters.
    let file: String
    /// In pixels. Known as soon as the file is there, and exact once it has been drawn.
    var size: CGSize?
    /// How much of it is here, from 0 to 1. Told to whoever shows the page.
    var progress = 0.0 { didSet { onProgress?(progress) } }
    var onProgress: ((Double) -> Void)?
    /// Its picture has been on screen.
    var isLoaded = false
    /// Height divided by width.
    var shape: CGFloat? { size.map { $0.height / max($0.width, 1) } }
    var isWide: Bool { shape.map { $0 < 0.9 } ?? false }

    init(chapter: String, index: Int, url: String, file: String) {
        (self.chapter, self.index, place, self.url, self.file) = (chapter, index, index, URL(string: url), file)
    }
    /// One before it went.
    func moveUp() { index -= 1 }
    static func == (a: ReaderPage, b: ReaderPage) -> Bool { a === b }
    func hash(into hasher: inout Hasher) { hasher.combine(ObjectIdentifier(self)) }
}
