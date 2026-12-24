import UIKit
import VendettaCore

/// Which chapters are open, and where they come from.
extension ReaderModel {
    func position(of chapter: Chapter) -> Int? { chapters.firstIndex { $0.id == chapter.id } }
    func next(after chapter: Chapter) -> Chapter? {
        guard let place = position(of: chapter) else { return nil }
        return chapters[..<place].last { !options.skipsRead || !isRead($0) }
    }

    func previous(before chapter: Chapter) -> Chapter? {
        guard let place = position(of: chapter) else { return nil }
        return chapters[(place + 1)...].first { !options.skipsRead || !isRead($0) }
    }

    func isRead(_ chapter: Chapter) -> Bool {
        history[chapter.id]?.finished == true || !unread.contains(chapter.id) && chapter.isRead(tracking: app.library?.entry(item.id)?.tracking)
    }

    func chapter(_ id: String?) -> ReaderChapter? { opened.first { $0.id == id } }
    /// Starts over at this chapter.
    func open(_ chapter: Chapter) {
        (origin, isSkimming, hasMoved, startOffset) = (nil, false, false, 0)
        if let ready = self.chapter(chapter.id), ready.isReady, let first = ready.pages.first, let pager {
            ready.counts = false
            return pager.go(to: first, offset: 0)
        }
        restart(ReaderChapter(chapter))
    }

    /// From the list of chapters.
    // parity: reader.back
    func jump(to chapter: Chapter) {
        let from = origin ?? here
        open(chapter)
        origin = from
    }
    var here: Origin? {
        current.isReady ? Origin(chapter: current.chapter, page: page, place: sourcePlace(in: current, page), total: current.total, offset: offset) : nil
    }
    /// The way back only shows while it leads somewhere else.
    var isAtOrigin: Bool { origin?.chapter.id == current.id && origin?.page == page }

    /// To where the last jump started.
    func goBack() {
        guard let origin else { return }
        self.origin = nil
        // The page may have been hidden since.
        if let ready = chapter(origin.chapter.id), ready.isReady, ready.total == origin.total, let page = ready.pages.first(where: { $0.place >= origin.place }) ?? ready.pages.last, let pager {
            isSkimming = true
            pager.go(to: page, offset: origin.offset)
        } else {
            restart(ReaderChapter(origin.chapter), at: (origin.place, origin.total, origin.offset))
        }
    }

    func restart(_ chapter: ReaderChapter, at place: (page: Int, pages: Int, offset: Double)? = nil) {
        remember()
        self.place = place
        isAutomatic = false
        opened.forEach { $0.work?.cancel() }
        store.stop()
        (current, opened, isAtTurn, page, offset) = (chapter, [chapter], false, 0, 0)
        load(chapter)
    }

    func retry(_ chapter: ReaderChapter) {
        load(chapter)
        pager?.reload()
    }

    /// Goes on at the same page from another source.
    func use(_ link: SourceLink) {
        links = [link] + links.filter { $0 != link }
        chosen = link
        let again = ReaderChapter(current.chapter)
        again.link = link
        restart(again, at: current.isReady ? (sourcePlace(in: current, page), current.total, offset) : place)
    }

    func pick(_ picked: SourceChapter, for chapter: ReaderChapter) {
        guard let link = chapter.link else { return }
        choosing = nil
        do { try app.core.chooseSourceChapter(tracker: tracker, series: item.id, link: link, chapter: chapter.chapter, picked: picked) } catch {
            chapter.state = .failed(error.core)
            return
        }
        chapter.isPicked = true
        guard chapter.isReady else { return retry(chapter) }
        let again = ReaderChapter(chapter.chapter)
        (again.link, again.isPicked) = (link, true)
        restart(again, at: (0, 0, 0))
    }

    func load(_ chapter: ReaderChapter) {
        chapter.work?.cancel()
        chapter.state = .loading
        chapter.work = Task { [self] in
            do {
                try await find(chapter)
                try Task.checkCancellation()
            } catch {
                if error.isCancellation { return }
                chapter.state = .failed(error.core)
            }
            guard opened.contains(where: { $0 === chapter }) else { return }
            if chapter === current, opened.count == 1 {
                if case .unsure = chapter.state { choosing = chapter }
                if chapter.isReady { start(chapter) }
            } else {
                pager?.reload()
            }
            let site = await app.core.chapterWebsite(chapter: chapter.chapter, link: chapter.link, found: chapter.found)
            if !Task.isCancelled { chapter.address = site.flatMap(URL.init(string:)) }
        }
    }

    func find(_ chapter: ReaderChapter) async throws {
        let order = chapter.link.map { first in [first] + links.filter { $0 != first } } ?? links
        let opened = try await app.core.openChapter(tracker: tracker, series: item.id, chapter: chapter.chapter, links: order, chosen: chosen, ignoresDownload: chapter.isPicked)
        try Task.checkCancellation()
        switch opened {
        case .downloaded(let link, let source, let files):
            (chapter.link, chapter.found) = (link, source)
            chapter.pages = files.enumerated().map { ReaderPage(chapter: chapter.id, index: $0, url: "", file: $1) }
        case .found(let link, let lookup, let index, let pages):
            let found = lookup.chapters[Int(index)]
            (chapter.link, chapter.lookup, chapter.found) = (link, shared(lookup, from: link), found)
            chapter.pages = pages.enumerated().map { index, url in
                ReaderPage(chapter: chapter.id, index: index, url: url, file: PageStore.file(link, found, page: index, of: pages.count))
            }
        case .unsure(let link, let lookup):
            (chapter.link, chapter.lookup) = (link, lookup)
            chapter.state = .unsure
            return
        }
        chapter.total = chapter.pages.count
        chapter.state = .ready
    }
    /// One list for all chapters: it can have thousands of entries.
    private func shared(_ lookup: ChapterLookup, from link: SourceLink) -> ChapterLookup {
        var lookup = lookup
        if let same = opened.first(where: { $0.link == link && $0.lookup?.chapters == lookup.chapters })?.lookup { lookup.chapters = same.chapters }
        return lookup
    }

    /// Opens what comes after or before, so that reading can go on.
    func extend(after chapter: ReaderChapter) {
        guard opened.last === chapter, let next = next(after: chapter.chapter) else { return }
        let new = ReaderChapter(next)
        new.link = chosen ?? chapter.link
        opened.append(new)
        load(new)
        pager?.reload()
    }

    func extend(before chapter: ReaderChapter) {
        guard opened.first === chapter, let previous = previous(before: chapter.chapter) else { return }
        let new = ReaderChapter(previous)
        new.link = chosen ?? chapter.link
        new.isFromEnd = true
        opened.insert(new, at: 0)
        load(new)
        pager?.reload()
    }

    /// Which page it is for the source.
    func sourcePlace(in chapter: ReaderChapter, _ page: Int) -> Int { chapter.pages.indices.contains(page) ? chapter.pages[page].place : page }
    /// Leaves out a page that looks like a hidden one. A chapter never becomes empty.
    func drop(_ page: ReaderPage) {
        guard let chapter = chapter(page.chapter), chapter.pages.count > 1, let index = chapter.pages.firstIndex(of: page) else { return }
        chapter.pages.remove(at: index)
        chapter.pages[index...].forEach { $0.moveUp() }
        alone.remove(page)
        if let origin, origin.chapter.id == chapter.id, index < origin.page { self.origin?.page -= 1 }
        if chapter === current { self.page = min(index < self.page ? self.page - 1 : self.page, chapter.pages.count - 1) }
        pager?.reload()
    }

    /// Everywhere, from now on. False when there is too little on it to know it by.
    // parity: reader.hide-page
    func hide(_ page: ReaderPage) async -> Bool {
        do {
            guard let look = try await store.look(page), let picture = try await store.thumbnail(page, pixels: 480).jpegData(compressionQuality: 0.7) else { return false }
            try app.core.hidePage(page: HiddenPage(look: look, picture: picture))
            drop(page)
            store.hide(look, among: opened.flatMap(\.pages))
        } catch { error.core.tell() }
        return true
    }

    /// The places between chapters, which are left out where they have nothing to say.
    func turn(after chapter: ReaderChapter) -> ReaderTurn? {
        guard let index = opened.firstIndex(where: { $0 === chapter }) else { return nil }
        guard index + 1 < opened.count else { return ReaderTurn(before: chapter.id, after: nil) }
        let next = opened[index + 1]
        if !options.showsTurns, next.isReady, chapter.isReady, missing(from: chapter.chapter, to: next.chapter) == 0 { return nil }
        return ReaderTurn(before: chapter.id, after: next.id)
    }

    var leadingTurn: ReaderTurn? {
        guard let index = opened.firstIndex(where: \.isReady) else { return nil }
        let first = opened[index]
        if index > 0 { return ReaderTurn(before: opened[index - 1].id, after: first.id) }
        return previous(before: first.chapter) == nil ? nil : ReaderTurn(before: nil, after: first.id)
    }

    /// Whole chapters that the tracker's list skips. The ones the reader skips are in that list.
    func missing(from: Chapter, to: Chapter) -> Int {
        guard let first = position(of: from), let last = position(of: to), last < first else { return 0 }
        return (last..<first).reduce(0) { $0 + Int(chapters[$1 + 1].missing(before: chapters[$1])) }
    }
}
