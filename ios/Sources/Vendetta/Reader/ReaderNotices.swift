import SwiftUI
import VendettaCore

// parity: reader.notes
extension ReaderModel {
    /// Shows a short message that disappears by itself.
    func showNotice(_ notice: ReaderNotice) {
        notices = queueNotice(notices: notices, notice: notice)
        UIAccessibility.post(notification: .announcement, argument: notice.text())
    }
    func dismissNotice(_ notice: ReaderNotice) { notices.removeAll { $0 == notice } }
    /// Runs the action of a notice, or declines it.
    func respond(to notice: ReaderNotice, isAccepted: Bool = true) {
        dismissNotice(notice)
        switch notice {
        case .prompt(let kind, let chapter): answerPrompt(kind, after: chapter, isAccepted: isAccepted)
        case .eraseHint, .sourceNotChanged, .chapterStarted, .favoriteRemoved, .copied: break
        case .favoriteAdded(let page):
            app.core.showErrors { try $0.removeFavoritePages(ids: [page.id]) }
            loadFavorites()
        case .contentHidden(let hashes): unhide(hashes, offersUndo: false)
        case .eraseSkipped(let hash): unhide([hash], offersUndo: false)
        case .pagesSkipped(let chapter, let pageCount, let pageIndices, let currentPage):
            guard let chapter = openChapters.first(where: { $0.id == chapter && [0, $0.sourcePageCount].contains(Int(pageCount)) }) else { return }
            restorePages(chapter.allPages.filter { pageIndices.contains(UInt32($0.sourceIndex)) })
            if let page = chapter.pages.first(where: { UInt32($0.sourceIndex) == currentPage }) { viewer?.go(to: page, offset: 0) }
        case .coverChanged(let previous):
            app.core.showErrors { try $0.setCustomCover(tracker: tracker, series: item.id, cover: previous) }
            app.coversChanged()
        case .partsRepeated(let chapter, let parts):
            guard let chapter = self.chapter(chapter.id) else { return }
            Task { await hide(parts, of: chapter) }
        case .marginsChanged(_, let previous, let scope): ReaderSettings.shared.change { try $0.changeReader(scope: scope, id: "padding", value: .number(number: previous)) }
        case .longStripDetected(let mode): ReaderSettings.shared.setMode(mode, for: scope)
        case .sourceChanged(let link):
            guard app.core.showErrors({ try $0.linkSource(tracker: tracker, series: item.id, link: link) }) != nil else { return }
            preferredLink = link
            app.linksChanged()
        }
    }

    /// Answers a question at the end of a chapter, for example whether to complete the series.
    // parity: reader.questions
    func answerPrompt(_ kind: LibraryPrompt, after chapter: Chapter, isAccepted: Bool = true) {
        if kind == .complete { completionChapter = nil }
        guard let step = app.core.showErrors({ try $0.answerLibraryPrompt(tracker: tracker, item: item, chapter: chapter, kind: kind, yes: isAccepted) }), let step else { return }
        app.offerUndo(step)
        app.librariesChanged()
        updateHistory()
    }
    /// Passes the saved history to the session. Has to be called when the user changes the progress elsewhere.
    func updateHistory() {
        app.core.logErrors { try session.updateHistory(history: $0.seriesHistory(tracker: tracker, series: item.id), unread: $0.chaptersMarkedUnread(tracker: tracker, series: item.id)) }
    }
}

struct ReaderNotices: View {
    let model: ReaderModel
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var place = UUID()

    var body: some View {
        let step = model.app.undoPlaces.last == place ? model.app.pendingUndo : nil
        Group {
            // parity: reader.saved
            if let step {
                pill(Text(step.label()).lineLimit(3).minimumScaleFactor(0.8)) { Button(T.undo.undo) { model.app.undoLastChange() } }
            } else if let notice = model.notices.first {
                pill(of: notice).task(id: notice) {
                    // The time only runs while the notice is visible.
                    try? await Task.sleep(for: .seconds(UIAccessibility.isVoiceOverRunning ? 20 : notice.durationSeconds()))
                    if !Task.isCancelled { model.dismissNotice(notice) }
                }
            }
        }
        .font(.subheadline)
        .foregroundStyle(.white)
        .environment(\.colorScheme, .dark)
        .transition(.opacity)
        // Above the slider and the buttons of automatic reading.
        .padding(.horizontal, Sizes.margin).padding(.bottom, model.showsControls || model.isAutomatic ? 150 : 24)
        .frame(maxHeight: .infinity, alignment: .bottom)
        .animation(reduceMotion ? nil : .snappy, value: model.notices)
        .animation(reduceMotion ? nil : .snappy, value: step.map(ObjectIdentifier.init))
        .modifier(UndoPlace(id: place))
    }
    @ViewBuilder private func pill(of notice: ReaderNotice) -> some View {
        if let actionLabel = notice.actionLabel() {
            pill(label(notice)) {
                if let declineLabel = notice.declineLabel() { Button(declineLabel) { model.respond(to: notice, isAccepted: false) } }
                Button(actionLabel) { model.respond(to: notice) }
            }
        } else {
            Button { model.dismissNotice(notice) } label: { label(notice).padding(.horizontal, 20).padding(.vertical, 10).frame(minHeight: 48).pillOverPage() }.buttonStyle(.plain)
        }
    }
    private func pill(_ label: some View, @ViewBuilder buttons: () -> some View) -> some View {
        HStack(spacing: 14) {
            label
            Group(content: buttons).fontWeight(.semibold).buttonStyle(.plain).lineLimit(1).fixedSize().frame(minHeight: 44).contentShape(.rect)
        }
        .padding(.horizontal, 20).padding(.vertical, 2).frame(minHeight: 48).pillOverPage()
    }
    @ViewBuilder private func label(_ notice: ReaderNotice) -> some View {
        let text = Text(notice.text()).lineLimit(3).minimumScaleFactor(0.8).multilineTextAlignment(.leading)
        if let symbol = notice.symbol() { Label { text } icon: { Image(systemName: symbol) } } else { text }
    }
}
