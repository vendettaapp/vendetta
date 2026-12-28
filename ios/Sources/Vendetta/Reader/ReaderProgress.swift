import UIKit
import VendettaCore

/// Reports the position to the session and does what the session answers.
extension ReaderModel {
    private var now: Double { CACurrentMediaTime() }
    /// The session with the current conditions. They are compared before every call that depends on them, so it never uses old ones.
    private var updatedSession: ReadingSession {
        let current = SessionConditions(options: options, isPrivate: isPrivate, isMetered: Connection.shared.isExpensive,
                                        downloadsNextChapters: AppSettings.shared.downloadAheadCount > 0, isLocked: AppLock.shared.isLocked, tracking: libraryEntry?.tracking)
        if current != sessionConditions {
            sessionConditions = current
            session.setConditions(conditions: current)
        }
        return session
    }
    /// Does what the session asks for.
    private func handle(_ update: SessionUpdate) {
        hasCountedProgress = update.hasCountedProgress
        let (core, tracker, item) = (app.core, tracker, item)
        for progressUpdate in update.progressUpdates { Self.writeQueue.async { core.logErrors { try $0.recordReading(tracker: tracker, item: item, reading: progressUpdate.progress, seconds: progressUpdate.seconds) } } }
        if let finished = update.finishedChapter.flatMap(chapter) { finishChapter(finished.chapter) }
        if update.shouldDownloadNext {
            let (chapters, current) = (chapters, current.id)
            Self.writeQueue.async { [downloads = app.downloads] in
                core.logErrors { try $0.downloadAhead(tracker: tracker, item: item, chapters: chapters, current: current) }
                Task { @MainActor in downloads.run("the next chapters are downloaded while reading") }
            }
        }
        if update.shouldOpenNext { appendChapter(after: current) }
    }
    private func finishChapter(_ chapter: Chapter) {
        let (app, tracker, item, isNewest) = (app, tracker, item, next(after: chapter) == nil)
        // Waits until the last pages are saved.
        Self.writeQueue.async {
            let result = Result { try app.core.finishChapter(tracker: tracker, item: item, chapter: chapter, isNewest: isNewest) }
            Task { @MainActor in
                do {
                    let completion = try result.get()
                    if completion.isSaved {
                        app.librariesChanged()
                        self.updateHistory()
                    }
                    app.offerUndo(completion.undo)
                    self.completionChapter = completion.canComplete ? chapter : nil
                    completion.prompt.map(self.showNotice)
                } catch { error.core.tell() }
            }
        }
    }

    func startReading(_ chapter: ReaderChapter) {
        let start = updatedSession.start(chapter: chapter.sessionChapter, position: startPosition, now: now)
        (page, offset, startPosition) = (Int(start.position.page), start.position.pageOffset, nil)
        lastPage = page
        reloadToken = UUID()
        loadAround([chapter.pages[page]])
        handle(start.update)
    }

    /// The visible point of a page, from 0 to 1. For a page above the middle of the screen it is the end, for one below it the start.
    func visibleCenter(of page: ReaderPage) -> Double {
        func position(_ chapter: String, _ page: Int) -> Int { (openChapters.firstIndex { $0.id == chapter } ?? 0) * 10_000 + page }
        let distance = position(page.chapter, page.index) - position(current.id, self.page)
        return distance == 0 ? offset : distance < 0 ? 1 : 0
    }

    // parity: reader.opening
    /// `lastPage` is the last one if two pages are side by side.
    func pageReached(_ page: ReaderPage, lastPage: ReaderPage? = nil, offset: Double) {
        // The page may have been hidden while it was visible.
        guard let chapter = chapter(page.chapter), chapter.pages.indices.contains(page.index), chapter.pages[page.index] == page else { return }
        self.offset = offset
        self.lastPage = (lastPage ?? page).index
        let isElsewhere = chapter !== current || page.index != self.page || isAtTransition
        guard isElsewhere || !hasCountedProgress else { return }
        if chapter !== current {
            // parity: reader.chapter-names
            options.chapterStartNotice(mode: mode, chapter: chapter.chapter.name, previousGroup: current.sourceChapter?.group, group: chapter.sourceChapter?.group).map(showNotice)
            current = chapter
        }
        if isElsewhere {
            (self.page, isAtTransition) = (page.index, false)
            updatePaperColor(page)
        }
        handle(updatedSession.pageReached(location: page.location, offset: offset, heightRatio: page.heightRatio.map(Double.init), now: now))
    }

    /// Has to be called for a new page, and again when its image is loaded.
    func updatePaperColor(_ page: ReaderPage) {
        guard options.background == .page, current.pages.indices.contains(self.page), current.pages[self.page] == page else { return }
        // Both halves of a split page have the same color.
        for region in [PageRegion.whole, .rotated, .left, .right, .stackedRightFirst, .stackedLeftFirst] {
            if let paperColor = loader.cachedPage(page, renderOptions(region))?.paperColor { return self.paperColor = paperColor }
        }
    }

    func transitionReached(_ transition: ReaderTransition) {
        if !isAtTransition {
            isAtTransition = true
            session.transitionReached()
        }
        // This is past the last page, even if some of the page was never visible.
        if let last = chapter(transition.before)?.pages.last { pageEndSeen(last) }
        transitionShown(transition)
    }

    /// Has to be called when a transition gets visible. Loads the chapter behind it.
    func transitionShown(_ transition: ReaderTransition) {
        if transition.after == nil, let before = chapter(transition.before) { appendChapter(after: before) }
        if transition.before == nil, let after = chapter(transition.after) { prependChapter(before: after) }
    }

    /// Loads the visible pages, and the ones that the session expects next.
    func loadAround(_ visiblePages: [ReaderPage]) {
        guard let first = visiblePages.first, let last = visiblePages.last else { return }
        let plan = updatedSession.loadPlan(first: first.location, last: last.location, now: now, isStrained: DeviceLoad.isHigh)
        func pages(_ locations: [PageLocation]) -> [ReaderPage] {
            locations.compactMap { location in chapter(location.chapter).flatMap { $0.pages.indices.contains(Int(location.page)) ? $0.pages[Int(location.page)] : nil } }
        }
        loader.spreadDetectionRatio = options.spreadDetectionRatio(mode: mode)
        loader.load(pages(plan.pages), decoding: pages(plan.pagesToDecode), renderOptions())
    }

    /// Has to be called when the end of a loaded page was visible.
    func pageEndSeen(_ page: ReaderPage) {
        guard let chapter = chapter(page.chapter), page == chapter.pages.last, page.isLoaded else { return }
        checkRepeatedParts(chapter)
        guard !chapter.isFinished else { return }
        handle(updatedSession.markEndSeen(chapter: chapter.id, now: now))
        chapter.isFinished = session.isFinished(chapter: chapter.id)
    }

    /// Moves to a page from the slider or the thumbnails.
    func scrub(to index: Int) {
        guard current.pages.indices.contains(index), index != page || isAtTransition else { return }
        returnPosition = returnPosition ?? currentReturnPosition
        session.startSkimming()
        viewer?.go(to: current.pages[index], offset: 0)
    }

    func continueReading() {
        session.stopSkimming()
        if returnPosition != nil { returnPosition = nil }
        recordInteraction()
    }

    /// Has to be called when the user moved the pages.
    func userMovedPages() {
        continueReading()
        if showsControls, !UIAccessibility.isVoiceOverRunning { showsControls = false }
    }

    /// Saves the current position.
    func saveProgress() { if current.isReady { handle(updatedSession.pause(offset: offset, now: now)) } }

    /// Has to be called when the app is in front again. The time in between doesn't count as reading.
    func resume() { session.resume(now: now) }

    /// Has to be called when the app lock is opened. Nothing counts as read before.
    func appUnlocked() {
        handle(updatedSession.unlock(now: now))
        for chapter in openChapters { chapter.isFinished = session.isFinished(chapter: chapter.id) }
    }
}
