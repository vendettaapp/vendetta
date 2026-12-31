import UIKit
import VendettaCore

/// Opens chapters and finds their pages.
extension ReaderModel {
    // parity: reader.skip-filtered
    func next(after chapter: Chapter) -> Chapter? {
        session.nextChapter(chapter: chapter.id, skipsRead: options.skipsRead, skipsFiltered: options.skipsFiltered, tracking: libraryEntry?.tracking).map { chapters[Int($0)] }
    }
    func previous(before chapter: Chapter) -> Chapter? {
        session.previousChapter(chapter: chapter.id, skipsRead: options.skipsRead, skipsFiltered: options.skipsFiltered, tracking: libraryEntry?.tracking).map { chapters[Int($0)] }
    }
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
        let jumpStart = jumpStart
        open(chapter)
        returnPosition = jumpStart
    }
    /// Where the way back leads after the next jump.
    var jumpStart: ReturnPosition? {
        session.jumpStart(last: returnPosition, current: current.isReady ? ReturnPosition(chapter: current.chapter, page: UInt32(page), position: positionInSource) : nil)
    }
    /// Whether the way back would lead to the current page. It is hidden then.
    var isAtReturnPosition: Bool { returnPosition?.isAt(chapter: current.id, page: UInt32(page)) == true }

    /// Returns to the position before the last jump.
    func goBack() {
        guard let returnPosition else { return }
        self.returnPosition = nil
        if let openChapter = chapter(returnPosition.chapter.id), openChapter.isReady, let page = returnPosition.pageIn(chapter: openChapter.sessionChapter), let viewer {
            session.startSkimming()
            viewer.go(to: openChapter.pages[Int(page)], offset: returnPosition.position.pageOffset)
        } else {
            showFromStart(ReaderChapter(returnPosition.chapter), at: returnPosition.position)
        }
    }

    func showFromStart(_ chapter: ReaderChapter, at position: ReadingPosition? = nil) {
        saveProgress()
        lastGroup = currentGroup
        startPosition = position
        isAutomatic = false
        openChapters.forEach { $0.cancelTasks() }
        loader.cancel(openChapters.flatMap(\.loadedPages))
        (current, openChapters, isAtTransition, page, lastPage, offset) = (chapter, [chapter], false, 0, 0, 0)
        load(chapter)
    }

    func retry(_ chapter: ReaderChapter) {
        load(chapter)
        viewer?.reload()
    }

    /// Other sources for the chapter of a page. Empty for a download.
    func otherSources(than page: ReaderPage) -> [SourceLink] {
        guard page.isFromSource, let link = chapter(page.chapter)?.link else { return [] }
        return links.filter { $0 != link }
    }

    /// Continues from another source, at the same page unless there is a `position`.
    // parity: reader.keep-source
    func switchSource(to link: SourceLink, at position: ReadingPosition? = nil) {
        links = sourceOrder(links: links, first: link)
        (pickedLink, untestedLink) = (link, link)
        let newChapter = ReaderChapter(current.chapter)
        newChapter.link = link
        showFromStart(newChapter, at: position ?? currentPosition)
    }
    /// Says which source the pages are from after the user picked one. One that didn't answer isn't asked again for the next chapter.
    private func checkPickedSource(_ shown: SourceLink?) {
        guard let picked = untestedLink, let shown else { return }
        untestedLink = nil
        if let notice = sourceNotice(wanted: picked, shown: shown, preferred: preferredLink) { showNotice(notice) }
        guard picked != shown else { return }
        links = sourceOrder(links: links, first: shown)
        pickedLink = nil
    }
    /// Opens the chapter again at the same page.
    func reopen() {
        let newChapter = ReaderChapter(current.chapter)
        newChapter.link = current.link
        showFromStart(newChapter, at: currentPosition)
    }
    /// The position to continue at when the chapter is loaded again, or from another source.
    private var currentPosition: ReadingPosition? { current.isReady ? current.rebuilder?.inImages(position: positionInSource) ?? positionInSource : startPosition }
    /// The current position among all pages of the source.
    private var positionInSource: ReadingPosition { ReadingPosition(page: UInt32(sourceIndex(in: current, page)), pageCount: UInt32(current.sourcePageCount), pageOffset: offset) }

    // parity: reader.releases
    func openRelease(_ release: SourceChapter) { if release != current.sourceChapter { matchChapter(release, for: current, at: currentPosition) } }
    /// Saves the match and loads the chapter again. Without `position` it starts at the first page, as the pages were from another chapter.
    func matchChapter(_ picked: SourceChapter, for chapter: ReaderChapter, at position: ReadingPosition? = nil) {
        guard let link = chapter.link else { return }
        chapterToMatch = nil
        if let comparison, comparison.unmatchedChapters[link] === chapter { return comparison.match(picked, on: link) }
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
                if chapter.isReady {
                    startReading(chapter)
                    checkPickedSource(chapter.link)
                }
            } else {
                if chapter.isReady { _ = session.addChapter(chapter: chapter.sessionChapter) }
                viewer?.reload()
            }
            if chapter.isReady { rebuildPages(chapter) }
            if chapter.isCachedVersion { await refreshPageUrls(chapter) }
            let website = await app.core.chapterWebsite(chapter: chapter.chapter, link: chapter.link, found: chapter.sourceChapter)
            if !Task.isCancelled { chapter.url = website.flatMap(URL.init(string:)) }
        }
    }

    // parity: reader.keeps
    func loadPages(_ chapter: ReaderChapter) async throws {
        let order = sourceOrder(links: links, first: chapter.link)
        let (tracker, series, id, pickedLink, isMatchedByUser) = (tracker, item.id, chapter.id, pickedLink, chapter.isMatchedByUser)
        let offlineChapter = try? await app.core.runInBackground { try $0.offlineChapter(tracker: tracker, series: series, chapter: id, links: order, pickedLink: pickedLink, ignoresDownload: isMatchedByUser) }
        try Task.checkCancellation()
        switch offlineChapter {
        case .downloaded(let link, let sourceChapter, let files):
            return try await showPages(chapter, link, sourceChapter, files.enumerated().map { ReaderPage(chapter: id, index: $0, cacheName: $1) })
        case .cached(let link, let sourceChapter, let pages):
            let cachedPages = pages.enumerated().map { ReaderPage(chapter: id, index: $0, $1) }
            let firstIndex = Int(session.firstPage(chapter: id, pageCount: UInt32(cachedPages.count), position: chapter === current ? startPosition : nil, isEnteredFromEnd: chapter.wasEnteredFromEnd))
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
        (chapter.link, chapter.sourceChapter, chapter.images) = (link, sourceChapter, pages)
        try await startRebuilding(chapter)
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
              openChapters.contains(where: { $0 === chapter }), pages.count == chapter.images.count else { return }
        (chapter.lookup, chapter.sourceChapter, chapter.releases) = (reuseLookup(lookup, from: link), lookup.chapters[Int(index)], releases)
        for (page, image) in zip(chapter.images, pages) { page.url = URL(string: image.url) }
        loader.urlsRenewed(chapter.loadedPages)
    }
    /// Shares one chapter list between the open chapters, as it can have thousands of entries.
    private func reuseLookup(_ lookup: ChapterLookup, from link: SourceLink) -> ChapterLookup {
        var lookup = lookup
        if let sharedLookup = openChapters.first(where: { $0.link == link && $0.lookup?.chapters == lookup.chapters })?.lookup { lookup.chapters = sharedLookup.chapters }
        return lookup
    }

    /// Loads the chapter behind the last open one, or the one before the first.
    func openNeighbor(of chapter: ReaderChapter, isNext: Bool) {
        guard let index = updatedSession.chapterToOpen(openChapters: openChapters.map(\.id), chapter: chapter.id, isNext: isNext) else { return }
        let neighbor = ReaderChapter(chapters[Int(index)])
        (neighbor.link, neighbor.wasEnteredFromEnd) = (pickedLink ?? chapter.link, !isNext)
        openChapters.insert(neighbor, at: isNext ? openChapters.count : 0)
        load(neighbor)
        viewer?.reload()
    }

    /// The index of a page among all pages of the source.
    func sourceIndex(in chapter: ReaderChapter, _ page: Int) -> Int { chapter.pages.indices.contains(page) ? chapter.pages[page].sourceIndex : page }
    /// Updates the pages of a chapter after some were hidden or shown again.
    func updateVisiblePages(_ chapter: ReaderChapter) {
        let pages = chapter.visiblePages
        guard pages != chapter.pages else {
            // The number of all pages may be known now.
            _ = session.addChapter(chapter: chapter.sessionChapter)
            return
        }
        chapter.pages = pages
        for (index, page) in pages.enumerated() { page.index = index }
        let newPage = session.addChapter(chapter: chapter.sessionChapter)
        unpairedPages.subtract(chapter.allPages.filter { !$0.isVisible })
        if let returnPage = returnPosition?.pageIn(chapter: chapter.sessionChapter) { returnPosition?.page = returnPage }
        if chapter === current, let newPage { (page, lastPage) = (Int(newPage), Int(newPage)) }
        viewer?.reload()
    }

    /// The open chapters and the transitions around them, as they follow each other.
    var parts: [ReaderPart] {
        session.parts(openChapters: openChapters.map { OpenChapter(id: $0.id, isReady: $0.isReady) }, options: options, mode: mode, tracking: libraryEntry?.tracking)
    }

    /// The number of chapters missing from the tracker's list. Chapters that the settings skip aren't missing.
    func missingChapterCount(from: Chapter, to: Chapter) -> Int {
        Int(session.missingChapterCount(from: from.id, to: to.id))
    }
}

extension ReaderTransition {
    /// The index of the same transition in `items`, after another chapter was opened. `nil` if it was removed.
    func index<T>(in items: [T], transition: (T) -> ReaderTransition?) -> Int? {
        let transitions = items.enumerated().compactMap { index, item in transition(item).map { (index, $0) } }
        return indexAmong(others: transitions.map(\.1)).map { transitions[Int($0)].0 }
    }
}
