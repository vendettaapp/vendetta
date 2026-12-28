import UIKit
import VendettaCore

/// Opens chapters and finds their pages.
extension ReaderModel {
    func next(after chapter: Chapter) -> Chapter? { session.nextChapter(chapter: chapter.id, skipsRead: options.skipsRead, tracking: libraryEntry?.tracking).map { chapters[Int($0)] } }
    func previous(before chapter: Chapter) -> Chapter? { session.previousChapter(chapter: chapter.id, skipsRead: options.skipsRead, tracking: libraryEntry?.tracking).map { chapters[Int($0)] } }
    func isRead(_ chapter: Chapter) -> Bool { session.isRead(chapter: chapter.id, tracking: libraryEntry?.tracking) }

    func chapter(_ id: String?) -> ReaderChapter? { openChapters.first { $0.id == id } }
    /// Opens a chapter, or returns to it if it is loaded.
    func open(_ chapter: Chapter) {
        returnPosition = nil
        if let openChapter = self.chapter(chapter.id), openChapter.isReady, let firstPage = openChapter.pages.first, let viewer {
            session.returnToChapter(chapter: chapter.id)
            return viewer.go(to: firstPage, offset: 0)
        }
        showFromStart(ReaderChapter(chapter))
    }

    /// Opens a chapter from the chapter list, with a way back.
    // parity: reader.back
    func jump(to chapter: Chapter) {
        let jumpStart = returnPosition ?? currentReturnPosition
        open(chapter)
        returnPosition = jumpStart
    }
    var currentReturnPosition: ReturnPosition? {
        current.isReady ? ReturnPosition(chapter: current.chapter, page: page, sourceIndex: sourceIndex(in: current, page), sourcePageCount: current.sourcePageCount, offset: offset) : nil
    }
    /// Whether the way back would lead to the current page. It is hidden then.
    var isAtReturnPosition: Bool { returnPosition?.chapter.id == current.id && returnPosition?.page == page }

    /// Returns to the position before the last jump.
    func goBack() {
        guard let returnPosition else { return }
        self.returnPosition = nil
        // The page may be hidden by now.
        if let openChapter = chapter(returnPosition.chapter.id), openChapter.isReady, openChapter.sourcePageCount == returnPosition.sourcePageCount, let page = openChapter.pages.first(where: { $0.sourceIndex >= returnPosition.sourceIndex }) ?? openChapter.pages.last, let viewer {
            session.startSkimming()
            viewer.go(to: page, offset: returnPosition.offset)
        } else {
            showFromStart(ReaderChapter(returnPosition.chapter), at: ReadingPosition(page: UInt32(returnPosition.sourceIndex), pageCount: UInt32(returnPosition.sourcePageCount), pageOffset: returnPosition.offset))
        }
    }

    func showFromStart(_ chapter: ReaderChapter, at position: ReadingPosition? = nil) {
        saveProgress()
        lastGroup = currentGroup
        startPosition = position
        isAutomatic = false
        openChapters.forEach { $0.loadTask?.cancel() }
        loader.cancel(openChapters.flatMap(\.allPages))
        (current, openChapters, isAtTransition, page, offset) = (chapter, [chapter], false, 0, 0)
        load(chapter)
    }

    func retry(_ chapter: ReaderChapter) {
        load(chapter)
        viewer?.reload()
    }

    /// Other sources for the chapter of a page. Empty for a download.
    func otherSources(than page: ReaderPage) -> [SourceLink] {
        guard page.url != nil, let link = chapter(page.chapter)?.link else { return [] }
        return links.filter { $0 != link }
    }

    /// Continues at the same page from another source.
    // parity: reader.keep-source
    func switchSource(to link: SourceLink) {
        if link != preferredLink { showNotice(.sourceChanged(link: link)) }
        links = [link] + links.filter { $0 != link }
        pickedLink = link
        let newChapter = ReaderChapter(current.chapter)
        newChapter.link = link
        showFromStart(newChapter, at: currentPosition)
    }
    /// Opens the chapter again at the same page. Pages that a download lacks can only come from its source.
    func loadMissingPages() {
        let newChapter = ReaderChapter(current.chapter)
        newChapter.link = current.link
        showFromStart(newChapter, at: currentPosition)
    }
    /// The position to continue at when the chapter is loaded again, or from another source.
    private var currentPosition: ReadingPosition? {
        current.isReady ? ReadingPosition(page: UInt32(sourceIndex(in: current, page)), pageCount: UInt32(current.sourcePageCount), pageOffset: offset) : startPosition
    }

    // parity: reader.releases
    func openRelease(_ release: SourceChapter) { if release != current.sourceChapter { matchChapter(release, for: current, at: currentPosition) } }
    /// Saves the match and loads the chapter again. Without `position` it starts at the first page, as the pages were from another chapter.
    func matchChapter(_ picked: SourceChapter, for chapter: ReaderChapter, at position: ReadingPosition? = nil) {
        guard let link = chapter.link else { return }
        chapterToMatch = nil
        do { try app.core.chooseSourceChapter(tracker: tracker, series: item.id, link: link, chapter: chapter.chapter, picked: picked) } catch {
            chapter.state = .failed(error.core)
            return
        }
        chapter.isMatchedByUser = true
        guard chapter.isReady else { return retry(chapter) }
        let newChapter = ReaderChapter(chapter.chapter)
        (newChapter.link, newChapter.isMatchedByUser) = (link, true)
        showFromStart(newChapter, at: position ?? ReadingPosition(page: 0, pageCount: 0, pageOffset: 0))
    }

    func load(_ chapter: ReaderChapter) {
        chapter.loadTask?.cancel()
        chapter.state = .loading
        chapter.loadTask = Task { [self] in
            do {
                try await loadPages(chapter)
                try Task.checkCancellation()
            } catch {
                if error.isCancellation { return }
                chapter.state = .failed(error.core)
            }
            guard openChapters.contains(where: { $0 === chapter }) else { return }
            if chapter === current, openChapters.count == 1 {
                if case .unmatched = chapter.state { chapterToMatch = chapter }
                if chapter.isReady { startReading(chapter) }
            } else {
                if chapter.isReady { session.addChapter(chapter: chapter.sessionChapter) }
                viewer?.reload()
            }
            if chapter.isCachedVersion { await refreshPageUrls(chapter) }
            let website = await app.core.chapterWebsite(chapter: chapter.chapter, link: chapter.link, found: chapter.sourceChapter)
            if !Task.isCancelled { chapter.url = website.flatMap(URL.init(string:)) }
        }
    }

    // parity: reader.keeps
    func loadPages(_ chapter: ReaderChapter) async throws {
        let order = chapter.link.map { link in [link] + links.filter { $0 != link } } ?? links
        let (tracker, series, id, pickedLink, isMatchedByUser) = (tracker, item.id, chapter.id, pickedLink, chapter.isMatchedByUser)
        let offlineChapter = try? await app.core.runInBackground { try $0.offlineChapter(tracker: tracker, series: series, chapter: id, links: order, pickedLink: pickedLink, ignoresDownload: isMatchedByUser) }
        try Task.checkCancellation()
        switch offlineChapter {
        case .downloaded(let link, let sourceChapter, let files):
            return try await showPages(chapter, link, sourceChapter, files.enumerated().map { ReaderPage(chapter: id, index: $0, cacheName: $1) })
        case .cached(let link, let sourceChapter, let pages):
            let cachedPages = pages.enumerated().map { ReaderPage(chapter: id, index: $0, $1) }
            let firstIndex = chapter.wasEnteredFromEnd ? cachedPages.count - 1 : Int(session.startingPosition(chapter: id, pageCount: UInt32(cachedPages.count), position: chapter === current ? startPosition : nil).page)
            // With the first page in the cache, the chapter opens at once. If the source fails, any cached page is enough.
            if !loader.isCached(cachedPages[firstIndex]) {
                do { return try await openFromSources(chapter, order) } catch {
                    if error.isCancellation || !cachedPages.contains(where: loader.isCached) { throw error }
                }
            }
            chapter.isCachedVersion = true
            try await showPages(chapter, link, sourceChapter, cachedPages)
            Task { await PageLoader.markAsUsed(pages.map(\.cacheName)) }
        case nil: try await openFromSources(chapter, order)
        }
    }
    private func showPages(_ chapter: ReaderChapter, _ link: SourceLink, _ sourceChapter: SourceChapter, _ pages: [ReaderPage]) async throws {
        if let progress = await app.core.startChapter(tracker: tracker, series: item.id, chapter: chapter.chapter, link: link, source: sourceChapter, isPrivate: isPrivate) { session.setRemoteProgress(progress: progress) }
        try Task.checkCancellation()
        (chapter.link, chapter.sourceChapter, chapter.allPages, chapter.sourcePageCount) = (link, sourceChapter, pages, pages.count)
        loadPageMarks(chapter)
        chapter.pages = chapter.visiblePages
        for (index, page) in chapter.pages.enumerated() { page.index = index }
        // The mode has to be known first. Otherwise a long strip would open in the paged mode and then switch.
        if openChapters.count == 1 {
            loader.spreadDetectionRatio = options.spreadDetectionRatio(mode: mode)
            await loader.measureFirstPages(chapter.pages, waitsForDownload: options.mode == .automatic && session.needsPageShapes())
            try Task.checkCancellation()
        }
        chapter.state = .ready
    }
    /// The group of the current chapter, which is preferred for the next one.
    // parity: reader.same-group
    private var currentGroup: String? { current.sourceChapter?.group ?? lastGroup }
    private func openFromSources(_ chapter: ReaderChapter, _ order: [SourceLink]) async throws {
        let result = try await app.core.openChapter(tracker: tracker, series: item.id, chapter: chapter.chapter, links: order, last: currentGroup, isPrivate: isPrivate)
        try Task.checkCancellation()
        switch result {
        case .found(let link, let lookup, let index, let pages, let releases):
            (chapter.lookup, chapter.releases) = (reuseLookup(lookup, from: link), releases)
            try await showPages(chapter, link, lookup.chapters[Int(index)], pages.enumerated().map { ReaderPage(chapter: chapter.id, index: $0, $1) })
        case .partial(let link, let sourceChapter, let files):
            try await showPages(chapter, link, sourceChapter, files.enumerated().map { ReaderPage(chapter: chapter.id, index: $0, cacheName: $1) })
        case .unmatched(let link, let lookup):
            (chapter.link, chapter.lookup) = (link, lookup)
            chapter.state = .unmatched
        }
    }
    /// Loads new image URLs from the source. If the number of pages changed, it is another version, and the open pages stay.
    // parity: reader.addresses
    func refreshPageUrls(_ chapter: ReaderChapter) async {
        guard let link = chapter.link, case .found(_, let lookup, let index, let pages, let releases)? = try? await app.core.openChapter(tracker: tracker, series: item.id, chapter: chapter.chapter, links: [link], last: chapter.sourceChapter?.group, isPrivate: isPrivate),
              openChapters.contains(where: { $0 === chapter }), pages.count == chapter.allPages.count else { return }
        (chapter.lookup, chapter.sourceChapter, chapter.releases) = (reuseLookup(lookup, from: link), lookup.chapters[Int(index)], releases)
        for (page, image) in zip(chapter.allPages, pages) { page.url = URL(string: image.url) }
        loader.urlsRenewed(chapter.allPages)
    }
    /// Shares one chapter list between the open chapters, as it can have thousands of entries.
    private func reuseLookup(_ lookup: ChapterLookup, from link: SourceLink) -> ChapterLookup {
        var lookup = lookup
        if let sharedLookup = openChapters.first(where: { $0.link == link && $0.lookup?.chapters == lookup.chapters })?.lookup { lookup.chapters = sharedLookup.chapters }
        return lookup
    }

    /// Loads the next chapter behind the last open one.
    func appendChapter(after chapter: ReaderChapter) {
        guard openChapters.last === chapter, let next = next(after: chapter.chapter) else { return }
        let nextChapter = ReaderChapter(next)
        nextChapter.link = pickedLink ?? chapter.link
        openChapters.append(nextChapter)
        load(nextChapter)
        viewer?.reload()
    }

    func prependChapter(before chapter: ReaderChapter) {
        guard openChapters.first === chapter, let previous = previous(before: chapter.chapter) else { return }
        let previousChapter = ReaderChapter(previous)
        previousChapter.link = pickedLink ?? chapter.link
        previousChapter.wasEnteredFromEnd = true
        openChapters.insert(previousChapter, at: 0)
        load(previousChapter)
        viewer?.reload()
    }

    /// The index of a page among all pages of the source.
    func sourceIndex(in chapter: ReaderChapter, _ page: Int) -> Int { chapter.pages.indices.contains(page) ? chapter.pages[page].sourceIndex : page }
    /// Updates the pages of a chapter after some were hidden or shown again.
    func updateVisiblePages(_ chapter: ReaderChapter) {
        let pages = chapter.visiblePages
        guard pages != chapter.pages else { return }
        let currentIndex = sourceIndex(in: chapter, page)
        func newIndex(of sourceIndex: Int) -> Int { pages.firstIndex { $0.sourceIndex >= sourceIndex } ?? pages.count - 1 }
        chapter.pages = pages
        for (index, page) in pages.enumerated() { page.index = index }
        session.addChapter(chapter: chapter.sessionChapter)
        unpairedPages.subtract(chapter.allPages.filter { !$0.isVisible })
        if let returnPosition, returnPosition.chapter.id == chapter.id { self.returnPosition?.page = newIndex(of: returnPosition.sourceIndex) }
        if chapter === current {
            page = newIndex(of: currentIndex)
            lastPage = page
        }
        viewer?.reload()
    }

    /// The transition after a chapter. Nil if it has nothing to show.
    func transition(after chapter: ReaderChapter) -> ReaderTransition? {
        guard let index = openChapters.firstIndex(where: { $0 === chapter }) else { return nil }
        guard index + 1 < openChapters.count else { return ReaderTransition(before: chapter.id, after: nil) }
        let next = openChapters[index + 1]
        let missingCount = UInt32(missingChapterCount(from: chapter.chapter, to: next.chapter))
        return options.chapterTransition(mode: mode, missingCount: missingCount, areBothLoaded: next.isReady && chapter.isReady).map { ReaderTransition(before: chapter.id, after: next.id, shows: $0) }
    }

    var leadingTransition: ReaderTransition? {
        guard let index = openChapters.firstIndex(where: \.isReady) else { return nil }
        let first = openChapters[index]
        if index > 0 { return ReaderTransition(before: openChapters[index - 1].id, after: first.id) }
        return previous(before: first.chapter) == nil ? nil : ReaderTransition(before: nil, after: first.id)
    }

    /// The number of chapters missing from the tracker's list. Chapters that the settings skip aren't missing.
    func missingChapterCount(from: Chapter, to: Chapter) -> Int {
        Int(session.missingChapterCount(from: from.id, to: to.id))
    }
}
