import SwiftUI
import VendettaCore

/// One page of the open chapter at all linked sources, to see which of them has the better pages.
// parity: reader.compare-sources
@Observable final class SourceComparison: Identifiable {
    let links: [SourceLink]
    private(set) var selected: SourceLink
    /// Counted in the pages of the source that was visible when the user last turned a page. So switching back and forth never moves it.
    private(set) var position: ReadingPosition
    /// Only of sources that were selected, as each costs requests.
    private(set) var pages: [SourceLink: [ReaderPage]] = [:]
    /// The current page of these sources, so that switching between them is instant.
    private(set) var images: [SourceLink: UIImage] = [:]
    private(set) var errors: [SourceLink: CoreError] = [:]
    /// The chapter at sources where it isn't clear which one it is, until the user picks it.
    private(set) var unmatchedChapters: [SourceLink: ReaderChapter] = [:]

    let chapter: Chapter
    private let core: Vendetta
    private let tracker: String
    private let series: String
    private let group: String?
    private let loader = PageLoader()
    private var tasks: [SourceLink: Task<Void, Never>] = [:]

    init(_ model: ReaderModel, _ page: ReaderPage, _ link: SourceLink) {
        (links, selected, chapter) = (model.links, link, model.current.chapter)
        (core, tracker, series, group) = (model.app.core, model.tracker, model.item.id, model.current.sourceChapter?.group)
        position = ReadingPosition(page: UInt32(page.sourceIndex), pageCount: UInt32(model.current.sourcePageCount), pageOffset: model.visibleCenter(of: page))
        // The reader keeps its own state in its pages.
        pages[link] = model.current.allPages.map { $0.copy() }
        load(link)
    }

    /// The position in the pages of the selected source. Nil before they are known.
    var selectedPosition: ReadingPosition? { pages[selected].map { matchingPosition(position: position, pageCount: UInt32($0.count)) } }

    func select(_ link: SourceLink) {
        selected = link
        load(link)
    }
    func canTurn(_ step: Int) -> Bool { selectedPosition.map { (0..<Int($0.pageCount)).contains(Int($0.page) + step) } ?? false }
    func turn(_ step: Int) {
        guard canTurn(step), let now = selectedPosition else { return }
        position = ReadingPosition(page: UInt32(Int(now.page) + step), pageCount: now.pageCount, pageOffset: 0.5)
        images = [:]
        // They were about the last page, unless the chapter itself couldn't be opened.
        errors = errors.filter { pages[$0.key] == nil }
        load(selected)
    }
    func retry() {
        loader.retryAll()
        errors[selected] = nil
        load(selected)
    }
    /// Saves which chapter of the source it is, and loads its page. The open chapter stays.
    func match(_ picked: SourceChapter, on link: SourceLink) {
        unmatchedChapters[link] = nil
        do { try core.chooseSourceChapter(tracker: tracker, series: series, link: link, chapter: chapter, picked: picked) } catch { return errors[link] = error.core }
        load(link)
    }
    func close() {
        tasks.values.forEach { $0.cancel() }
        loader.close(pages.values.flatMap(\.self))
    }

    private func load(_ link: SourceLink) {
        guard tasks[link] == nil, images[link] == nil, errors[link] == nil, unmatchedChapters[link] == nil else { return }
        tasks[link] = Task {
            do { try await loadImage(link) } catch { if !Task.isCancelled { errors[link] = error.core } }
            tasks[link] = nil
        }
    }
    private func loadImage(_ link: SourceLink) async throws {
        if pages[link] == nil {
            switch try await core.openChapterToCompare(tracker: tracker, series: series, chapter: chapter, link: link, last: group) {
            case .found(_, _, _, let images, _): pages[link] = images.enumerated().map { ReaderPage(chapter: chapter.id, index: $0, $1) }
            case .partial(_, _, let files): pages[link] = files.enumerated().map { ReaderPage(chapter: chapter.id, index: $0, cacheName: $1) }
            case .unmatched(_, let lookup):
                let unmatched = ReaderChapter(chapter)
                (unmatched.link, unmatched.lookup, unmatched.state) = (link, lookup, .unmatched)
                unmatchedChapters[link] = unmatched
            }
        }
        // The user may turn the page meanwhile.
        while let pages = pages[link], !pages.isEmpty, images[link] == nil {
            try Task.checkCancellation()
            let (shown, place) = (position, matchingPosition(position: position, pageCount: UInt32(pages.count)))
            do {
                let image = try await loader.visibleCrop(pages[Int(place.page)], centerY: place.pageOffset)
                if shown == position { images[link] = image }
            } catch _ where shown != position {}
        }
    }
}

extension ReaderModel {
    /// Whether there is another source to compare the open page with.
    var canCompareSources: Bool { links.count > 1 && current.isReady && current.pages.indices.contains(page) && current.link.map(links.contains) == true }
    func compareSources() {
        guard canCompareSources, let link = current.link else { return }
        isAutomatic = false
        comparison = SourceComparison(self, current.pages[page], link)
    }
}

/// Shows the same page of one source after the other. The zoom and the visible part stay.
struct SourceComparisonScreen: View {
    let model: ReaderModel
    let comparison: SourceComparison
    @Environment(\.palette) private var palette

    @Environment(\.verticalSizeClass) private var verticalSizeClass

    var body: some View {
        // Nothing stands on the page, or its lower part could not be compared. Where there is little height, all buttons are in one row.
        let isShort = verticalSizeClass == .compact
        VStack(spacing: 12) {
            // In the same place as in the reader.
            HStack(spacing: 12) {
                Button { model.comparison = nil } label: { RoundLabel(symbol: "xmark") }.accessibilityLabel(T.common.cancel)
                if isShort { sources(margin: 0) }
                if let pageText {
                    Text(pageText).font(.subheadline.weight(.semibold)).monospacedDigit().padding(.horizontal, Sizes.margin).frame(minHeight: 44).pillOverPage()
                        .fixedSize(horizontal: isShort, vertical: false).frame(maxWidth: isShort ? nil : .infinity)
                } else if !isShort { Spacer() }
                if isShort { buttons } else { Color.clear.frame(width: 44, height: 44) }
            }
            .padding(.horizontal, Sizes.margin).padding(.top, 8)
            ZoomView(image: comparison.images[comparison.selected])
                .accessibilityElement().accessibilityAddTraits(.isImage).accessibilityLabel(pageText ?? comparison.selected.sourceName)
                .overlay { state }
            if !isShort {
                sources(margin: Sizes.margin)
                buttons.padding(.horizontal, Sizes.margin)
            }
        }
        .padding(.bottom, 8)
        .buttonStyle(.plain)
        .foregroundStyle(.white)
        .background { Color.black.ignoresSafeArea() }
        .environment(\.colorScheme, .dark)
        // Without an element around them, each button would be modal by itself, and hide the others from VoiceOver.
        .accessibilityElement(children: .contain)
        .accessibilityAddTraits(.isModal)
        .accessibilityAction(.escape) { model.comparison = nil }
        .onDisappear { comparison.close() }
    }

    private func sources(margin: CGFloat) -> some View {
        ScrollViewReader { row in
            Sideways(margin: margin) {
                HStack(spacing: 8) {
                    ForEach(comparison.links, id: \.self) { link in
                        let isSelected = link == comparison.selected
                        Button { comparison.select(link) } label: {
                            Text(link.sourceName).font(.subheadline.weight(.semibold)).lineLimit(1).padding(.horizontal, 18).frame(minHeight: 44)
                                .foregroundStyle(isSelected ? palette.onPrimary : .white).pill(prominent: isSelected, palette: palette)
                        }
                        .accessibilityAddTraits(isSelected ? .isSelected : [])
                    }
                }
            }
            .onChange(of: comparison.selected, initial: true) { withAnimation(.snappy) { row.scrollTo(comparison.selected, anchor: .center) } }
        }
        .fixedSize(horizontal: false, vertical: true)
    }
    private var buttons: some View {
        HStack(spacing: 12) {
            turnButton(T.inputAction.back, "chevron.left", -1)
            Button { model.read(comparison) } label: { CropBoxLabel(text: T.reader.readWithThisSource).pill(prominent: false, palette: palette) }
                .buttonStyle(PressStyle())
                .disabled(comparison.selected == model.current.link || comparison.selectedPosition == nil)
            turnButton(T.inputAction.forward, "chevron.right", 1)
        }
    }

    private var pageText: String? { comparison.selectedPosition.map { T.library.pageOf(page: $0.page + 1, pages: $0.pageCount) } }
    @ViewBuilder private var state: some View {
        let link = comparison.selected
        if let error = comparison.errors[link] {
            ErrorView(error: error) { comparison.retry() }.frame(maxWidth: 420)
        } else if let unmatched = comparison.unmatchedChapters[link] {
            UnmatchedChapterView(model: model, chapter: unmatched)
        } else if comparison.images[link] == nil {
            ProgressView().tint(.white)
        }
    }
    private func turnButton(_ name: String, _ symbol: String, _ step: Int) -> some View {
        Button { comparison.turn(step) } label: { RoundLabel(symbol: symbol) }.accessibilityLabel(name).disabled(!comparison.canTurn(step))
    }
}

private extension ReaderModel {
    func read(_ comparison: SourceComparison) {
        self.comparison = nil
        switchSource(to: comparison.selected, at: comparison.selectedPosition)
    }
}
