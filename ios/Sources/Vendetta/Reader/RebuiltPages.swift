import Foundation
import VendettaCore

/// Puts pages back together that a website glued into one image or cut in the middle.
// parity: reader.separate-pages
extension ReaderModel {
    /// Has to be called when settings change. The chapter opens again at the same place if it gets other pages.
    func updateRebuilding() {
        let isOn = app.core.logErrors { try $0.rebuildsPages(tracker: tracker, series: item.id, direction: direction) } ?? false
        guard isOn != rebuildsPages else { return }
        rebuildsPages = isOn
        session.forgetPageShapes()
        defaultMode = session.defaultMode()
        reopen()
    }

    /// Finds the first pages of a chapter that isn't visible yet.
    func startRebuilding(_ chapter: ReaderChapter) async throws {
        let names = chapter.images.map(\.cacheName)
        chapter.rebuilder = app.core.logErrors { try $0.pageRebuilder(tracker: tracker, series: item.id, chapter: chapter.id, images: names, isOn: rebuildsPages) }
        // The place can only be found among all pages.
        if session.startsElsewhere(chapter: chapter.id, position: chapter === current ? startPosition : nil, isEnteredFromEnd: chapter.wasEnteredFromEnd) { await measureImages(chapter, isOpening: true) { true } }
        try Task.checkCancellation()
        setPages(of: chapter)
        chapter.pages = chapter.visiblePages
        for (index, page) in chapter.pages.enumerated() { page.index = index }
    }
    /// Finds the other pages while the first ones are read.
    func rebuildPages(_ chapter: ReaderChapter) {
        guard chapter.rebuilder?.isComplete() == false else { return }
        chapter.rebuildTask = Task { [weak self, weak chapter] in
            guard let self, let chapter else { return }
            await measureImages(chapter) {
                // Usual pages are only downloaded as far ahead as always. Others need a look at the whole chapter.
                let place = chapter === self.current ? self.page : 0
                return chapter.rebuilder?.hasChanges() == true || chapter.pages.prefix { !$0.isUndecided }.count - place < max(Int(self.options.preloadPageCount), 2)
            }
        }
    }
    /// Measures the images in their order. Those that aren't downloaded wait until `isNeeded`. `isOpening` means that nothing is visible yet.
    private func measureImages(_ chapter: ReaderChapter, isOpening: Bool = false, isNeeded: () -> Bool) async {
        guard let rebuilder = chapter.rebuilder else { return }
        loader.pin(chapter.images, isOn: true)
        defer { loader.pin(chapter.images, isOn: false) }
        for (index, image) in chapter.images.enumerated() where rebuilder.needsMeasuring(image: UInt32(index)) {
            var copy: GrayscaleImage?
            var isLoaded = false
            while !isLoaded {
                if loader.isCached(image) || isNeeded() {
                    do {
                        copy = try await loader.imageCopy(image, next: rebuilder.hasChanges() ? chapter.images.dropFirst(index + 1).prefix(2) : [])
                        isLoaded = true
                    } catch {
                        // Until the image can be had, reading goes on with the images as they are.
                        if !Task.isCancelled, !error.isCancellation, isOpening || image.error != nil, rebuilder.pause() { showRebuiltPages(chapter) }
                        if isOpening { return }
                    }
                }
                if !isLoaded { try? await Task.sleep(for: .seconds(0.3)) }
                if Task.isCancelled { return }
            }
            let height = copy == nil ? (try? await loader.imageSize(image))?.height ?? 0 : 0
            // Looking for pages takes too long for the main thread.
            let hasNewPages = await Task.detached { [copy] in
                copy.map { rebuilder.measure(image: UInt32(index), copy: $0) } ?? rebuilder.keepWhole(image: UInt32(index), height: UInt32(height))
            }.value
            if Task.isCancelled { return }
            // First, as progress that is saved from now on refers to them.
            if rebuilder.isComplete() { saveRebuiltPages(chapter) }
            if hasNewPages { showRebuiltPages(chapter) }
        }
    }
    private func saveRebuiltPages(_ chapter: ReaderChapter) {
        guard let rebuilder = chapter.rebuilder, !isPrivate else { return }
        app.core.logErrors { try $0.saveRebuiltPages(tracker: tracker, series: item.id, chapter: chapter.id, rebuilder: rebuilder) }
    }
    private func setPages(of chapter: ReaderChapter) {
        let plans = chapter.rebuilder?.pages() ?? []
        // A chapter can have the same image twice.
        var known = Dictionary(grouping: chapter.allPages.filter { !$0.pieces.isEmpty }, by: \.cacheName)
        chapter.allPages = plans.isEmpty ? chapter.images : plans.enumerated().map { index, plan in
            let page = if let name = plan.cacheName {
                known[name]?.popLast() ?? ReaderPage(chapter: chapter.id, index: index, cacheName: name, pieces: plan.pieces.map { (chapter.images[Int($0.image)], $0) })
            } else { chapter.images[Int(plan.pieces[0].image)] }
            (page.sourceIndex, page.isUndecided) = (index, !plan.isReady)
            return page
        }
        chapter.sourcePageCount = chapter.rebuilder?.isComplete() == false ? 0 : chapter.allPages.count
        loadPageMarks(chapter)
    }
    private func showRebuiltPages(_ chapter: ReaderChapter) {
        guard chapter.isReady else { return }
        let oldPage = chapter === current && chapter.pages.indices.contains(page) ? chapter.pages[page] : nil
        setPages(of: chapter)
        // The viewer goes to the page that shows the same, which isn't reading.
        if let oldPage, !chapter.allPages.contains(oldPage) { session.startSkimming() }
        updateVisiblePages(chapter)
        // Even if all pages stay, more of them can be shown now.
        viewer?.reload()
        // Paged viewers do that themselves, once no finger moves them.
        if mode.isLongStrip(), let page = oldPage.flatMap(replacement) { viewer?.go(to: page, offset: 0) }
    }
    /// The page that begins with the same row of an image as `page`, which isn't in the chapter anymore. `nil` if it still is.
    func replacement(of page: ReaderPage) -> ReaderPage? {
        guard let chapter = chapter(page.chapter), !chapter.allPages.contains(page), let image = chapter.images.firstIndex(where: { $0 == page.images.first }),
              let index = chapter.rebuilder?.pageAt(image: UInt32(image), row: page.pieces.first?.piece.rows.start ?? 0) else { return nil }
        return chapter.pages.first { $0.sourceIndex == Int(index) }
    }

    // MARK: By hand

    func canJoin(_ page: ReaderPage) -> Bool { chapter(page.chapter).map { page.sourceIndex + 1 < $0.allPages.count && !$0.allPages[page.sourceIndex + 1].isUndecided && $0.allPages[page.sourceIndex + 1].isVisible } ?? false }
    func hasRebuiltPages(_ page: ReaderPage) -> Bool { chapter(page.chapter)?.rebuilder?.hasChanges() ?? false }
    func joinWithNext(_ page: ReaderPage) async throws {
        try await changePages(around: page, isWithNext: true) { rebuilder, _ in rebuilder.joinWithNext(page: UInt32(page.sourceIndex)) }
    }
    /// `height` is the place of the line, from 0 to 1.
    func split(_ page: ReaderPage, at height: Double) async throws {
        try await changePages(around: page) { rebuilder, sizes in
            rebuilder.split(page: UInt32(page.sourceIndex), height: height, widths: page.images.compactMap { sizes[$0].map { UInt32($0.width) } })
        }
    }
    func showOriginalImages(_ page: ReaderPage) async throws {
        try await changePages(around: page) { rebuilder, _ in
            rebuilder.reset()
            return true
        }
    }
    /// Whether the user wanted the original images, although the setting is on.
    func canRebuildAgain(_ page: ReaderPage) -> Bool { rebuildsPages && !hasRebuiltPages(page) && chapter(page.chapter)?.rebuilder?.isByHand() == true }
    func rebuildAgain(_ page: ReaderPage) {
        guard let chapter = chapter(page.chapter) else { return }
        chapter.rebuilder?.restart()
        saveRebuiltPages(chapter)
        reopen()
    }
    private func changePages(around page: ReaderPage, isWithNext: Bool = false, _ change: (PageRebuilder, [ReaderPage: CGSize]) -> Bool) async throws {
        guard let chapter = chapter(page.chapter), let rebuilder = chapter.rebuilder else { return }
        let next = isWithNext && chapter.allPages.indices.contains(page.sourceIndex + 1) ? chapter.allPages[page.sourceIndex + 1] : nil
        // The parts of a page can only be told by the size of their images.
        var sizes: [ReaderPage: CGSize] = [:]
        for image in page.images + (next?.images ?? []) { sizes[image] = try await loader.imageSize(image) }
        guard openChapters.contains(where: { $0 === chapter }) else { return }
        for (index, image) in chapter.images.enumerated() { if let size = sizes[image] { rebuilder.setHeight(image: UInt32(index), height: UInt32(size.height)) } }
        guard change(rebuilder, sizes) else { return }
        saveRebuiltPages(chapter)
        let (skipped, unpaired) = (chapter.allPages.filter(\.isSkipped), chapter.allPages.filter(unpairedPages.contains))
        showRebuiltPages(chapter)
        restoreMarks(skipped: skipped, unpaired: unpaired, of: chapter)
    }
}

private extension ReaderPage {
    /// The images that the page consists of.
    var images: [ReaderPage] { pieces.isEmpty ? [self] : pieces.map(\.image) }
}
