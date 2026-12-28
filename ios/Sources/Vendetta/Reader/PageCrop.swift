import SwiftUI
import UIKit
import VendettaCore

/// Pages that the user is cropping an area from.
struct PageCrop: Identifiable {
    let id = UUID()
    let name: String
    let files: [URL]
    let pages: [DecodedPage]
    let sizes: [CropPage]
    let isStacked: Bool
    let sheet: CropSheet
    /// The suggested area.
    let initialBox: CGRect
}

// parity: reader.cut-out
extension ReaderModel {
    /// Opens the crop screen, together with the pages next to this one, as drawings can continue there.
    func startCrop(_ page: ReaderPage) async throws {
        let (adjacent, isStacked) = viewer?.adjacentPages(page) ?? ([page], true)
        let pages = adjacent.filter { $0 === page || loader.isCached($0) }
        var (files, decodedPages, sizes): ([URL], [DecodedPage], [CropPage]) = ([], [], [])
        for page in pages {
            let (decodedPage, copy, file) = try await loader.loadForErasing(page)
            files.append(file)
            decodedPages.append(decodedPage)
            sizes.append(CropPage(width: copy.originalWidth, height: copy.originalHeight))
        }
        guard eraseDraft == nil, pageCrop == nil, openChapters.contains(where: { $0.allPages.contains(page) }), let index = pages.firstIndex(where: { $0 === page }) else { return }
        let sheet = layOutPages(pages: sizes, isStacked: isStacked)
        let crop = initialCrop(sheet: sheet, page: UInt32(index), centerY: visibleCenter(of: page), isStacked: isStacked)
        let initialBox = CGRect(x: crop.x, y: crop.y, width: crop.width, height: crop.height)
        isAutomatic = false
        pageCrop = PageCrop(name: fileName(of: page), files: files, pages: decodedPages, sizes: sizes, isStacked: isStacked, sheet: sheet, initialBox: initialBox)
    }
}

struct CropScreen: View {
    let model: ReaderModel
    let pageCrop: PageCrop
    @State private var box: CGRect
    @State private var isBusy = false
    @State private var sharedPicture: SharedImage?
    @Environment(\.palette) private var palette

    init(model: ReaderModel, pageCrop: PageCrop) {
        (self.model, self.pageCrop) = (model, pageCrop)
        _box = State(initialValue: pageCrop.initialBox)
    }

    var body: some View {
        let rects = pageCrop.sheet.pageRects.map { CGRect(x: $0.x, y: $0.y, width: $0.width, height: $0.height) }
        CropBoxScreen(pages: Array(zip(pageCrop.pages, rects)), canvas: CGSize(width: pageCrop.sheet.width, height: pageCrop.sheet.height),
                      hint: T.reader.boxWhatYouWant, box: $box, cancel: { model.pageCrop = nil }) {
            Button {
                crop {
                    UIPasteboard.general.setData($0, forPasteboardType: "public.jpeg")
                    model.pageCrop = nil
                    model.showNotice(.copied)
                }
            } label: { CropBoxLabel(text: T.common.copy).pill(prominent: false, palette: palette) }
            Button { crop { sharedPicture = try await SharedImage.writeFile($0, name: pageCrop.name) } } label: {
                CropBoxLabel(text: T.readerButton.share).foregroundStyle(palette.onPrimary).pill(prominent: true, palette: palette)
            }
        }
        .disabled(isBusy)
        .sheet(item: $sharedPicture) { ShareSheet(files: [$0.file]).presentationDetents([.medium, .large]) }
    }

    private func crop(_ then: @escaping (Data) async throws -> Void) {
        isBusy = true
        Task {
            let plan = VendettaCore.planCrop(pages: pageCrop.sizes, isStacked: pageCrop.isStacked, area: CropRect(x: box.minX, y: box.minY, width: box.width, height: box.height))
            do { try await then(try await PageLoader.crop(pageCrop.files, pageCrop.sizes, plan)) } catch { error.core.tell() }
            isBusy = false
        }
    }
}

extension PageLoader {
    /// Decodes one page at a time, as all of them may not fit into memory.
    @concurrent
    nonisolated static func crop(_ files: [URL], _ sizes: [CropPage], _ plan: CropPlan) async throws -> Data {
        guard let context = PageCleaner.whiteContext(Int(plan.width), Int(plan.height)) else { throw notAnImageError }
        for piece in plan.pieces {
            try autoreleasepool {
                let (from, to) = (piece.sourceRect, piece.targetRect)
                guard let image = fullSizeImage(files[Int(piece.page)]) else { throw notAnImageError }
                // Very large images are decoded at a lower resolution.
                let scale = CGFloat(image.width) / CGFloat(max(sizes[Int(piece.page)].width, 1))
                let sourceRect = CGRect(x: CGFloat(from.x) * scale, y: CGFloat(from.y) * scale, width: CGFloat(from.width) * scale, height: CGFloat(from.height) * scale)
                guard let cropped = image.cropping(to: sourceRect.integral) else { throw notAnImageError }
                context.interpolationQuality = .high
                // The y axis of Core Graphics points up.
                context.draw(cropped, in: CGRect(x: Int(to.x), y: Int(plan.height) - Int(to.y + to.height), width: Int(to.width), height: Int(to.height)))
            }
        }
        guard let data = context.makeImage().flatMap({ UIImage(cgImage: $0).jpegData(compressionQuality: 0.95) }) else { throw notAnImageError }
        return data
    }
}
