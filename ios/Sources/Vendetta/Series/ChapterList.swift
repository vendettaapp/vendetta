import SwiftUI
import VendettaCore

// parity: chapters.joined, chapters.gone, chapters.list, chapters.language, chapters.mark-read
struct ChapterList: View {
    let model: ChapterListModel
    @Environment(AppSettings.self) private var settings
    @Environment(\.palette) private var palette

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            if let chapters = model.chapters, let listed = model.listed {
                if hasControls { controls(chapters.isEmpty ? nil : listed.content.readableIds.count).disabled(model.selection != nil).padding(.horizontal, Sizes.margin).padding(.bottom, listed.content.timeLeft == nil && model.expectedRelease == nil ? 6 : 0) }
                // parity: chapters.expected, chapters.time-left
                let notes = [listed.content.timeLeft, model.expectedRelease].compactMap { $0 }.joined(separator: " · ")
                if !notes.isEmpty { Text(notes).font(.caption).foregroundStyle(palette.muted).padding(.horizontal, Sizes.margin).padding(.bottom, 10) }
                if let source = model.sourceWithoutSeries { lostSeriesNotice(source) } else if let lacks = model.missingInSources { missingInSourcesNotice(lacks) }
                if listed.content.items.isEmpty {
                    if chapters.isEmpty {
                        ContentUnavailableView(T.chapters.noChapters, systemImage: "book.closed", description: model.languages.count > 1 ? Text(T.chapters.nothingIsOutInThis) : nil)
                    } else {
                        let isFiltered = model.options.chapterFilter != nil
                        ContentUnavailableView {
                            Label(listed.content.emptyText, systemImage: isFiltered ? "line.3.horizontal.decrease" : "eye.slash")
                        } description: {
                            if !isFiltered { Text(T.chapters.allChaptersAreFromGroups) }
                        } actions: {
                            if isFiltered { PillButton(title: T.chapters.showAll) { model.options.chapterFilter = nil } }
                        }
                    }
                }
                Group { if listed.options.layout == .grid { ChapterGrid(model: model, listed: listed) } else { rows(listed) } }
                    .onGeometryChange(for: Bool.self) { list in
                        let place = list.frame(in: .global)
                        return place.minY < -300 && place.maxY > 300
                    } action: { isDeep in withAnimation(.snappy) { model.isScrolledFar = isDeep } }
            } else if let error = model.error {
                // Another language may still load.
                if hasControls { controls(nil).padding(.horizontal, Sizes.margin) }
                if let source = model.sourceWithoutSeries { lostSeriesNotice(source) }
                ErrorView(error: error, compact: true) { await model.retry() }
            } else {
                PlaceholderView(shape: .placeholderShape(.compact))
            }
        }
    }

    private func rows(_ listed: ChapterListModel.LoadedList) -> some View {
        let (selection, downloads) = (model.selection, model.downloads)
        return LazyVStack(spacing: 0) {
            ForEach(Array(listed.content.items.enumerated()), id: \.element.id) { index, row in
                if let chapter = listed.chaptersById[row.id] {
                    if row.missingAboveCount > 0 { missingChaptersRow(Int(row.missingAboveCount), between: [listed.content.items[index - 1].id, row.id]) }
                    if let volume = row.volumeHeading { VolumeRow(model: model, volume: volume, listed: listed) }
                    ChapterRow(chapter: chapter, row: row, download: downloads[row.id], isSelected: selection.map { $0.ids.contains(row.id) }) {
                        if let selection { selection.toggle(row.id) } else { model.open(chapter) }
                    }
                    .background(palette.link.opacity(model.highlightedChapter == row.id ? 0.25 : 0))
                    .striped(index, palette)
                    // parity: chapters.swipe
                    .swipeToAct(left: swipe(settings.options.swipeLeft, chapter, row), right: swipe(settings.options.swipeRight, chapter, row), background: palette.background)
                    .contextMenu { ChapterMenu(model: model, chapter: chapter, row: row, listed: listed) }
                    if !palette.style.isStriped { Divider().padding(.leading, 16) }
                }
            }
        }
    }

    private func swipe(_ swipe: ChapterSwipe, _ chapter: Chapter, _ row: ChapterListItem) -> SwipeAction? {
        guard model.selection == nil, let act = chapterSwipeAction(swipe: swipe, isRead: row.isRead, isBookmarked: row.isBookmarked, isDownloadedOrQueued: model.downloads[row.id] != nil, hasSource: !model.links.isEmpty) else { return nil }
        return SwipeAction(act, palette) {
            switch act {
            case .read: model.markRead([chapter])
            case .unread: model.markUnread([chapter])
            case .bookmark: model.bookmark([chapter], true)
            case .removeBookmark: model.bookmark([chapter], false)
            case .download: model.download([chapter])
            case .removeDownload: model.removeDownload(chapter)
            }
        }
    }

    // parity: sources.lost-series
    private func lostSeriesNotice(_ source: String) -> some View {
        VStack(alignment: .leading, spacing: Sizes.lines) {
            Text(T.chapters.sourceLostSeries(source: source)).font(.footnote).foregroundStyle(palette.muted)
            Button(T.chapters.findAgain) { model.sources.isLinking = true }.font(.footnote.weight(.semibold)).foregroundStyle(palette.link)
        }
        .buttonStyle(.borderless)
        .padding(.horizontal, Sizes.margin).padding(.bottom, 10)
    }

    private func missingInSourcesNotice(_ count: UInt32) -> some View {
        HStack(spacing: Sizes.gap) {
            VStack(alignment: .leading, spacing: Sizes.lines) {
                Text(T.finding.newerElsewhere(count)).font(.footnote).foregroundStyle(palette.muted)
                Button(T.finding.findAnother) { model.sources.isLinking = true }.font(.footnote.weight(.semibold)).foregroundStyle(palette.link)
            }
            Spacer(minLength: 0)
            Button(T.common.hide, systemImage: "xmark", action: model.dismissMissingInSources).labelStyle(.iconOnly).font(.footnote).foregroundStyle(palette.muted)
        }
        .buttonStyle(.borderless)
        .padding(.horizontal, Sizes.margin).padding(.bottom, 10)
    }

    // parity: chapters.ignore-gap
    private func missingChaptersRow(_ count: Int, between ids: [String]) -> some View {
        VStack(spacing: 0) {
            Menu {
                Button(T.chapters.notMissing, systemImage: "checkmark") { model.ignoreGap(between: ids) }
            } label: {
                Text(T.counts.missingChapters(count)).font(.caption.weight(.medium)).foregroundStyle(palette.muted).frame(maxWidth: .infinity, minHeight: 32).contentShape(.rect)
            }
            .buttonStyle(.plain)
            .disabled(model.selection != nil)
            Divider().padding(.leading, 16)
        }
        .background(palette.fill.opacity(0.35))
    }

    /// Without chapters there is nothing to sort or filter, but another language can have some.
    private var hasChapters: Bool { model.chapters?.isEmpty == false }
    private var hasControls: Bool { hasChapters || model.languages.count > 1 }

    private func controls(_ count: Int?) -> some View {
        LabelValueLayout(spacing: 8) {
            if let count {
                Text(T.counts.chapters(count)).font(.subheadline.weight(.semibold)).foregroundStyle(palette.text)
            }
            HStack(spacing: 8) { choices }.frame(maxWidth: .infinity, alignment: .trailing)
        }
        .frame(minHeight: 44)
    }

    @ViewBuilder private var choices: some View {
        if model.languages.count > 1 {
            Menu {
                Picker(T.chapters.language, selection: Binding(get: { model.language }, set: { model.choose(language: $0, forAll: false) })) {
                    ForEach(idsByName(names: Dictionary(model.languages.map { ($0, name($0)) }) { a, _ in a }), id: \.self) { Text(name($0)).tag($0) }
                }
                if settings.chapterLanguage != model.language {
                    Divider()
                    Button(T.chapters.useForAllSeries) { model.choose(language: model.language, forAll: true) }
                }
            } label: { control(name(model.language), symbol: "chevron.up.chevron.down") }
        }
        if hasChapters {
            Button { withAnimation(.snappy) { model.options.isOldestFirst.toggle() } } label: {
                control(model.options.isOldestFirst ? T.chapters.oldest : T.chapters.newest, symbol: model.options.isOldestFirst ? "arrow.up" : "arrow.down")
            }
            .buttonStyle(.plain)
            .accessibilityHint(T.chapters.reversesTheOrder)
            Button { model.showsOptions = true } label: {
                Image(systemName: "line.3.horizontal.decrease").chip(on: model.options.chapterFilter != nil, palette: palette)
            }
            .buttonStyle(.plain)
            .accessibilityLabel(T.chapters.chapterOptions)
            .accessibilityAddTraits(model.options.chapterFilter != nil ? .isSelected : [])
        }
    }

    private func control(_ text: String, symbol: String) -> some View {
        HStack(spacing: 4) {
            Text(text).lineLimit(1)
            Image(systemName: symbol).font(.caption2.bold())
        }
        .chip(palette: palette)
    }

    private func name(_ code: String) -> String { Texts.locale.localizedString(forIdentifier: code) ?? code }
}

/// Floats over a long list of chapters, once its beginning is above the screen.
// parity: chapters.jump
struct ContinuePointButton: View {
    let model: ChapterListModel
    @Environment(\.palette) private var palette

    var body: some View {
        if model.isScrolledFar, model.selection == nil, let view = model.listed?.content, !view.jumps.isEmpty {
            Menu {
                if let first = view.items.first { Button(T.chapters.top, systemImage: "arrow.up.to.line") { model.scrollTo(first.id, highlights: false) } }
                if let next = view.resume { Button(T.chapterOptions.goToWhereYouAre, systemImage: "book") { model.scrollTo(next.id) } }
                SwiftUI.Section { ForEach(view.jumps, id: \.id) { jump in Button(jump.label) { model.scrollTo(jump.id) } } }
            } label: {
                Label(T.chapters.jumpTo, systemImage: "arrow.up.arrow.down").font(.subheadline.weight(.semibold)).foregroundStyle(palette.text)
                    .padding(.horizontal, 16).frame(minHeight: 44)
                    .pill(prominent: false, palette: palette)
            }
            .menuOrder(.fixed)
            .padding(Sizes.margin)
            .transition(.opacity)
        }
    }
}

extension Chapter: Identifiable {}

/// Loads the chapters, and shows what opens on top of their list.
struct ChapterListEffects: View {
    @Bindable var model: ChapterListModel
    let scroll: (String) -> Void
    @Environment(\.perform) private var perform
    @Environment(\.palette) private var palette

    private struct PreloadKey: Equatable {
        let chapter: String?
        let links: [SourceLink]
        let isReading: Bool
    }

    var body: some View {
        let next = model.listed?.content.resume?.id
        Color.clear
            .task(id: "\(model.language) \(model.refreshes)") { await model.load() }
            .task(id: model.listKey) { await model.loadList() }
            .task(id: PreloadKey(chapter: next, links: model.links, isReading: model.activeReader != nil)) { await model.preload(next) }
            // Once the list has it. As a change, that would be too early.
            .task(id: model.scrollTarget) {
                guard let wanted = model.scrollTarget else { return }
                scroll(wanted)
                model.highlightedChapter = model.highlightsTarget ? wanted : nil
                model.scrollFinished()
            }
            .task(id: model.highlightedChapter) {
                guard model.highlightedChapter != nil, (try? await Task.sleep(for: .seconds(1.6))) != nil else { return }
                withAnimation(.easeOut(duration: 0.6)) { model.highlightedChapter = nil }
            }
            .namePrompt(T.chapters.rightNumber, isPresented: Binding(get: { model.renumberedChapter != nil }, set: { if !$0 { model.renumberedChapter = nil } }), name: $model.typedNumber, placeholder: T.chapters.number, keyboard: .decimalPad) { [chapter = model.renumberedChapter] number in
                if let chapter { model.setNumber(number, of: chapter) }
            }
            .sheet(isPresented: $model.showsOptions) { ChapterOptionsSheet(model: model).environment(\.palette, palette) }
            .sheet(item: $model.openComments) { CommentsSheet(page: $0.page) }
            .sheet(item: $model.openedChapter, onDismiss: model.closed) { chapter in
                ChapterSheet(chapter: chapter, model: model) { page in
                    model.openedChapter = nil
                    perform.open(.page(page))
                }
            }
            .fullScreenCover(item: $model.activeReader) { ReaderScreen(model: $0) }
    }
}

extension SwipeAction {
    /// For a row that stands for chapters.
    init(_ act: ChapterSwipeAction, _ palette: Palette, perform: @escaping () -> Void) {
        self = switch act {
        case .read: SwipeAction(title: T.chapters.markAsRead, symbol: "checkmark", color: palette.primary, perform: perform)
        case .unread: SwipeAction(title: T.chapters.markAsUnread, symbol: "arrow.uturn.backward", color: palette.muted, perform: perform)
        case .bookmark: SwipeAction(title: T.chapters.bookmark, symbol: "bookmark", color: palette.link, perform: perform)
        case .removeBookmark: SwipeAction(title: T.chapters.removeBookmark, symbol: "bookmark.slash", color: palette.muted, perform: perform)
        case .download: SwipeAction(title: T.chapters.downloadIt, symbol: "arrow.down.circle", color: palette.link, perform: perform)
        case .removeDownload: SwipeAction(title: T.chapters.removeDownload, symbol: "trash", color: .red, perform: perform)
        }
    }
}
