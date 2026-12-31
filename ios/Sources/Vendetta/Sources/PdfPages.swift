import Foundation
import PDFKit
import UIKit
import VendettaCore

/// Draws the pages of a PDF, which the core can't read, as pictures in a folder.
nonisolated enum PdfPages {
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
        guard let drawn = pdfPageSize(width: size.width, height: size.height) else { return nil }
        let format = UIGraphicsImageRendererFormat()
        (format.scale, format.opaque) = (1, true)
        let whole = CGRect(x: 0, y: 0, width: Int(drawn.width), height: Int(drawn.height))
        return UIGraphicsImageRenderer(size: whole.size, format: format).jpegData(withCompressionQuality: 0.85) { context in
            UIColor.white.setFill()
            context.fill(whole)
            context.cgContext.translateBy(x: 0, y: whole.height)
            context.cgContext.scaleBy(x: whole.width / size.width, y: -whole.height / size.height)
            page.draw(with: .cropBox, to: context.cgContext)
        }
    }
}
