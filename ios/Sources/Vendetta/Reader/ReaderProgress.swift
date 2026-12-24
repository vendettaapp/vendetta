import UIKit
import VendettaCore

/// Where the reader is, and what of that is remembered.
extension ReaderModel {
    func start(_ chapter: ReaderChapter) {
        let count = chapter.pages.count
        (page, offset) = (0, 0)
        let known = history[chapter.id]
        if let last = place ?? known.map({ (Int($0.page), Int($0.pages), $0.offset) }), last.pages > 0 || last.page > 0 {
            // Another source may cut the chapter differently. Other apps' backups don't say into how many pages.
            let isSame = last.pages == count || last.pages == 0
            let page = isSame ? last.page : last.page * count / last.pages
            // What was read to the end starts over.
            if place != nil || page < count - 1 || known?.finished != true { (self.page, offset) = (min(page, count - 1), isSame ? last.offset : 0) }
        }
        place = nil
        since = .now
        (isSkimming, hasMoved, startOffset) = (false, false, offset)
        visit = UUID()
        look(at: [chapter.pages[page]])
        prepareNext()
    }

    var savesData: Bool { !options.aheadOnMobile && Connection.shared.isExpensive }
    /// Near the end, the next chapter gets ready.
    func prepareNext() {
        if AppSettings.shared.downloadsAhead > 0, !isPrivate, current.counts, ahead != current.id {
            ahead = current.id
            try? app.core.downloadAhead(tracker: tracker, item: item, chapters: chapters, current: current.id)
            app.downloads.run()
        }
        if options.loadsNextChapter, !savesData, current.pages.count - page <= max(Int(options.ahead), 5) { extend(after: current) }
    }

    /// The part of a page that is on screen, from 0 to 1. Of a page above the middle that is its end, of one below its start.
    func middle(of page: ReaderPage) -> Double {
        func order(_ chapter: String, _ page: Int) -> Int { (opened.firstIndex { $0.id == chapter } ?? 0) * 10_000 + page }
        let distance = order(page.chapter, page.index) - order(current.id, self.page)
        return distance == 0 ? offset : distance < 0 ? 1 : 0
    }

    func reached(_ page: ReaderPage, offset: Double) {
        guard let chapter = chapter(page.chapter) else { return }
        let isElsewhere = chapter !== current || page.index != self.page || isAtTurn
        // Reading on from the chapter before is reading. Going back into it isn't yet.
        var hasRead = page.index != self.page
        if chapter !== current {
            hasRead = (opened.firstIndex { $0 === chapter } ?? 0) > (opened.firstIndex { $0 === current } ?? 0)
            if !hasRead { startOffset = offset }
            remember()
            current = chapter
        }
        self.offset = offset
        if page.index <= chapter.pages.count / 2 { chapter.isFromEnd = false }
        // parity: reader.opening
        if hasMoved, !isSkimming, !chapter.counts {
            // Within a very long page, about a screen counts as much as another page.
            chapter.counts = hasRead || abs(offset - startOffset) >= min(0.5, 2 / (page.shape ?? 1))
            if chapter.counts, !isElsewhere { prepareNext() }
        }
        guard isElsewhere else { return }
        self.page = page.index
        isAtTurn = false
        findPaper(page)
        remember()
        prepareNext()
    }

    /// Also when the picture came after the page.
    func findPaper(_ page: ReaderPage) {
        guard options.backdrop == .page, current.pages.indices.contains(self.page), current.pages[self.page] == page else { return }
        // Halves of a page have the same paper.
        for part in [LeafPart.whole, .rotated, .left, .right] {
            if let found = store.ready(page, treatment(part))?.paper { return paper = found }
        }
    }

    func reached(_ turn: ReaderTurn) {
        isAtTurn = true
        // Past the last page, whether or not all of it was on screen.
        if let last = chapter(turn.before)?.pages.last { seen(last) }
        see(turn)
    }

    /// The place between chapters is on screen.
    func see(_ turn: ReaderTurn) {
        if turn.after == nil, let before = chapter(turn.before) { extend(after: before) }
        if turn.before == nil, let after = chapter(turn.after) { extend(before: after) }
    }

    /// Loads what is on screen, then what comes after it, then a little of what came before.
    func look(at visible: [ReaderPage]) {
        guard let first = visible.first, let last = visible.last else { return }
        let all = opened.flatMap(\.pages)
        guard let start = all.firstIndex(of: first), let end = all.firstIndex(of: last) else { return }
        let ahead = all[(end + 1)...].prefix(savesData ? 1 : Int(options.ahead))
        store.want(visible + ahead + all[..<start].suffix(2).reversed())
        for page in ahead.prefix(2) where store.ready(page, treatment()) == nil {
            let treatment = treatment()
            Task { _ = try? await store.picture(page, treatment) }
        }
    }

    /// The end of this page was on screen, with its picture there.
    func seen(_ page: ReaderPage) {
        guard let chapter = chapter(page.chapter), page.index == chapter.pages.count - 1, page.isLoaded, hasMoved, !isSkimming, !chapter.isFinished, !chapter.isFromEnd else { return }
        chapter.isFinished = true
        guard !isPrivate else { return }
        remember(chapter, finished: true)
        do {
            if try app.core.finishChapter(tracker: tracker, item: item, chapter: chapter.chapter) { app.librariesEdited() }
        } catch { error.core.tell() }
    }

    /// Along the slider, or from the list of pages.
    func skim(to index: Int) {
        guard current.pages.indices.contains(index), index != page || isAtTurn else { return }
        origin = origin ?? here
        isSkimming = true
        pager?.go(to: current.pages[index], offset: 0)
    }

    func goOn() {
        (isSkimming, hasMoved, origin) = (false, true, nil)
        // Someone is there again.
        if isAsleep { isAsleep = false }
    }

    /// A finger or a button moved the pages.
    func moved() {
        goOn()
        if showsControls, options.scrollHides, !UIAccessibility.isVoiceOverRunning { showsControls = false }
    }

    /// Writes down where the reader is.
    func remember() { remember(current, finished: false) }
    func remember(_ chapter: ReaderChapter, finished: Bool) {
        // Nobody looks at one page for longer; the phone was put down.
        let seconds = UInt32(min(max(Date.now.timeIntervalSince(since), 0), 180))
        since = .now
        guard !isPrivate, chapter.isReady, chapter.counts || finished else { return }
        let last = chapter.pages.count - 1
        let isEnd = chapter !== current || chapter.isFinished && page >= last - 2
        // A short last page is never in the middle of the screen, but read all the same.
        let page = isEnd ? chapter.total - 1 : sourcePlace(in: chapter, page)
        let reading = Reading(chapter: chapter.id, name: chapter.chapter.name, page: UInt32(page), offset: chapter === current ? offset : 0,
                              pages: UInt32(chapter.total), finished: finished || history[chapter.id]?.finished == true, readAt: 0)
        history[chapter.id] = reading
        let (core, tracker, item) = (app.core, tracker, item)
        Self.writer.async { try? core.recordReading(tracker: tracker, item: item, reading: reading, seconds: seconds) }
    }

    /// The app came back, and the time away wasn't reading.
    func resume() { since = .now }
}
