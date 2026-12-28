import Foundation
import PDFKit
import UIKit
import VendettaCore

/// Draws the pages of a PDF, which the core can't read, as pictures in a folder.
nonisolated enum PdfPages {
    private static let maxWidth: CGFloat = 1600
    /// Some are one long strip.
    private static let maxHeight: CGFloat = 10_000

    static func draw(_ file: URL) throws -> URL {
        guard let book = PDFDocument(url: file) else { throw CoreError.Plugin(reason: T.files.damaged(reason: file.lastPathComponent)) }
        guard !book.isLocked else { throw CoreError.Plugin(reason: T.files.locked) }
        let limits = pdfLimits()
        let tooLarge = CoreError.Plugin(reason: T.sources.theFileIsTooLarge)
        guard book.pageCount <= limits.maxPageCount else { throw tooLarge }
        var left = Int64(clamping: limits.maxByteCount)
        let folder = URL.temporaryDirectory.appending(path: UUID().uuidString)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        do {
            for index in 0..<book.pageCount {
                try autoreleasepool {
                    guard let page = book.page(at: index), let picture = render(of: page) else { return }
                    try picture.write(to: folder.appending(path: String(format: "%05d.jpg", index + 1)))
                    left -= Int64(picture.count)
                    if left < 0 { throw tooLarge }
                }
            }
            return folder
        } catch {
            try? FileManager.default.removeItem(at: folder)
            throw error
        }
    }

    private static func render(of page: PDFPage) -> Data? {
        let box = page.bounds(for: .cropBox).size
        let size = page.rotation % 180 == 0 ? box : CGSize(width: box.height, height: box.width)
        guard size.width > 0, size.height > 0 else { return nil }
        let scale = min(maxWidth / size.width, maxHeight / size.height)
        let format = UIGraphicsImageRendererFormat()
        (format.scale, format.opaque) = (1, true)
        let whole = CGRect(x: 0, y: 0, width: (size.width * scale).rounded(), height: (size.height * scale).rounded())
        return UIGraphicsImageRenderer(size: whole.size, format: format).jpegData(withCompressionQuality: 0.85) { context in
            UIColor.white.setFill()
            context.fill(whole)
            context.cgContext.translateBy(x: 0, y: whole.height)
            context.cgContext.scaleBy(x: scale, y: -scale)
            page.draw(with: .cropBox, to: context.cgContext)
        }
    }
}
