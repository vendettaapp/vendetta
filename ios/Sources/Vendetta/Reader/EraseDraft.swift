import UIKit
import VendettaCore

/// A page on which the user selects an area to hide in all chapters.
struct EraseDraft: Identifiable {
    let id = UUID()
    /// The decoded file. The page can get another one meanwhile.
    let file: URL
    let page: DecodedPage
    let copy: GrayscaleImage
    /// The suggested area, in pixels of the page.
    let area: PixelRect
}

// parity: reader.hide-page
extension ReaderModel {
    /// Has to be called when the hidden parts or the availability of inpainting may have changed.
    func updateHiddenParts() {
        let hiddenPages = app.core.logErrors { try $0.hiddenPages() } ?? []
        guard hiddenPages.map(\.hash) != hiddenHashes || canInpaint != Inpainting.isReady else { return }
        (hiddenHashes, canInpaint) = (hiddenPages.map(\.hash), Inpainting.isReady)
        // The visible page first, then the pages after it, then those before it.
        let pages = openChapters.flatMap(\.allPages)
        let start = pages.firstIndex { $0.chapter == current.id && $0.sourceIndex >= sourceIndex(in: current, page) } ?? 0
        // Preparing the eraser takes too long for the main thread.
        let eraser = hiddenPages.isEmpty ? nil : Task { [core = app.core, canInpaint] in try? await core.runInBackground { try $0.createPageEraser(canInpaint: canInpaint) } }
        loader.setEraser(eraser, for: Array(pages[start...] + pages[..<start].reversed()))
    }

    /// Shows a page again after hidden parts were erased or restored.
    func pageErased(_ page: ReaderPage) {
        if let chapter = openChapters.first(where: { $0.id == page.chapter }) { updateVisiblePages(chapter) }
        guard page.isLoaded, !page.isEmpty else { return }
        let options = renderOptions(page)
        runWhileOpen { [self] in
            // The old image stays until the new one is decoded.
            _ = try? await loader.decodedPage(page, options)
            viewer?.redraw(page)
        }
    }

    /// Tells the neighboring page that a hidden part is cut off at the edge, as the rest alone may be too small to be recognized. Returns that page if this is new.
    func shareNeighborMatch(_ page: ReaderPage, _ match: PartialMatch) -> ReaderPage? {
        let neighborIndex = page.sourceIndex + (match.isOnPreviousPage ? -1 : 1)
        guard let next = openChapters.first(where: { $0.id == page.chapter })?.allPages.first(where: { $0.sourceIndex == neighborIndex }),
              !next.neighborPartialMatches.contains(where: { $0.hash == match.hash && $0.isOnPreviousPage == match.isOnPreviousPage }) else { return nil }
        next.neighborPartialMatches.append(match)
        return next
    }

    /// The user rubbed over an area of a page.
    func pageRubbed(_ page: ReaderPage, _ region: PageRegion, _ area: EraseArea) {
        guard eraseDraft == nil, menuPage == nil else { return }
        if AppSettings.shared.vibrates { UIImpactFeedbackGenerator(style: .medium).impactOccurred() }
        runWhileOpen { await self.selectArea(page, region, area: area) }
    }

    /// Opens the screen to hide an area of a page. `area` is relative to the visible region, from 0 to 1. Nil means the whole page.
    func selectArea(_ page: ReaderPage, _ region: PageRegion = .whole, area: EraseArea?) async {
        do {
            let (decodedPage, copy, file) = try await loader.loadForErasing(page)
            var target = PixelRect(x: 0, y: 0, width: copy.originalWidth, height: copy.originalHeight)
            if let area {
                let processing = await loader.withChapterCrop(page, renderOptions(page, region)).processing
                target = try await app.core.runInBackground { _ in findEraseTarget(copy: copy, area: mapAreaToPage(copy: copy, area: area, region: region, processing: processing)) }
            }
            // The user may have opened another chapter meanwhile.
            guard eraseDraft == nil, openChapters.contains(where: { $0.allPages.contains(page) }) else { return }
            isAutomatic = false
            dismissNotice(.eraseHint)
            eraseDraft = EraseDraft(file: file, page: decodedPage, copy: copy, area: target)
        } catch { if !error.isCancellation { error.core.tell() } }
    }

    // parity: reader.repeats
    /// Offers to hide what is repeated at the end of a chapter, such as credits and banners. Has to be called when the end is visible.
    func checkRepeatedParts(_ chapter: ReaderChapter) {
        guard options.asksAboutRepeatedPages, !isPrivate, !chapter.isEndCompared else { return }
        chapter.isEndCompared = true
        let pages = pagesToCompare(pageCount: UInt32(chapter.sourcePageCount))
        let (tracker, series, id) = (tracker, item.id, chapter.id)
        runWhileOpen { [self] in
            var copies: [GrayscaleImage] = []
            for index in pages where chapter.allPages.indices.contains(Int(index)) {
                guard let copy = try? await loader.grayscaleCopy(chapter.allPages[Int(index)]) else { return }
                copies.append(copy)
            }
            let found = copies
            let parts = try? await app.core.runInBackground { try $0.findRepeatedParts(tracker: tracker, series: series, chapter: id, pages: pages, copies: found) }
            if let parts, !parts.isEmpty { showNotice(.partsRepeated(chapter: chapter.chapter, parts: parts)) }
        }
    }
    /// Hides parts of a chapter's pages in all chapters.
    func hide(_ parts: [RepeatedPart], of chapter: ReaderChapter) async {
        do {
            var hashes: [ImageHash] = []
            for part in parts where chapter.allPages.indices.contains(Int(part.page)) {
                let (_, copy, file) = try await loader.loadForErasing(chapter.allPages[Int(part.page)])
                let thumbnail = try await PageLoader.croppedThumbnail(file, part.area, of: copy)
                if let hash = try await app.core.runInBackground({ try $0.hidePageRegion(copy: copy, area: part.area, thumbnail: thumbnail) }) { hashes.append(hash) }
            }
            if !hashes.isEmpty { showNotice(.contentHidden(hashes: hashes)) }
            updateHiddenParts()
        } catch { if !error.isCancellation { error.core.tell() } }
    }

    /// Hides an area in all chapters. Returns false if the area is too plain to be recognized.
    func hideArea(_ area: PixelRect, of eraseDraft: EraseDraft) async -> Bool {
        do {
            let (copy, canInpaint) = (eraseDraft.copy, Inpainting.isReady)
            let thumbnail = try await PageLoader.croppedThumbnail(eraseDraft.file, area, of: copy)
            guard let hash = try await app.core.runInBackground({ try $0.hidePageRegion(copy: copy, area: area, thumbnail: thumbnail) }) else { return false }
            self.eraseDraft = nil
            if AppSettings.shared.vibrates { UINotificationFeedbackGenerator().notificationOccurred(.success) }
            let isStillVisible = (try? await app.core.runInBackground { try $0.canErase(hash: hash, copy: copy, canInpaint: canInpaint) }) == false
            showNotice(isStillVisible ? .eraseSkipped(hash: hash) : .contentHidden(hashes: [hash]))
            updateHiddenParts()
        } catch { error.core.tell() }
        return true
    }

    /// Shows hidden parts again in all chapters.
    func unhide(_ hashes: [ImageHash], offersUndo: Bool = true) {
        let step = app.core.showErrors { try $0.unhidePages(hashes: hashes) } ?? nil
        if offersUndo { app.offerUndo(step) }
        updateHiddenParts()
    }

    /// Shows the hint about rubbing once.
    func showEraseHint() {
        if options.erasesByRubbing, app.core.logErrors({ try $0.shouldShowEraseHint() }) == true { showNotice(.eraseHint) }
    }
}
