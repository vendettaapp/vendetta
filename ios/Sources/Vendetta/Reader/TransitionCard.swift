import SwiftUI
import VendettaCore

/// The card before the first page, between two chapters and after the last page.
struct TransitionCard: View {
    let model: ReaderModel
    let transition: ReaderTransition
    /// The series that is suggested at the end.
    @State private var nextSeries: NextSeries?
    @State private var expectedRelease: String?

    var body: some View {
        // A chapter that isn't open yet comes from the tracker's list.
        let (from, to) = (model.chapter(transition.before), model.chapter(transition.after))
        let before = from?.chapter ?? to.flatMap { model.previous(before: $0.chapter) }
        let after = to?.chapter ?? from.flatMap { model.next(after: $0.chapter) }
        switch transition.shows {
        case .card: card(from, to, before, after)
        case .line: line(from, to)
        }
    }

    // parity: reader.thin-breaks
    private func line(_ from: ReaderChapter?, _ to: ReaderChapter?) -> some View {
        HStack(spacing: 12) {
            Rectangle().frame(height: 1).opacity(0.3)
            Text(to.map { chapterStartText(chapter: $0.chapter.name, previousGroup: from?.sourceChapter?.group, group: $0.sourceChapter?.group) } ?? "").font(.footnote.weight(.semibold)).lineLimit(1).layoutPriority(1)
            Rectangle().frame(height: 1).opacity(0.3)
        }
        .padding(.horizontal, Sizes.margin)
        .modifier(TransitionBackground(model: model))
    }

    private func card(_ from: ReaderChapter?, _ to: ReaderChapter?, _ before: Chapter?, _ after: Chapter?) -> some View {
        // The end of a series has more buttons than fit on a phone that is held sideways.
        ViewThatFits(in: .vertical) {
            cardContent(from, to, before, after)
            ScrollView { cardContent(from, to, before, after).frame(maxWidth: .infinity) }
        }
        .task(id: after == nil && from != nil) {
            guard after == nil, from != nil else { return }
            let (tracker, series, chapters) = (model.tracker, model.item.id, model.chapters)
            expectedRelease = try? await model.app.core.runInBackground { $0.expectedReleaseText(tracker: tracker, series: series, chapters: chapters) }
            nextSeries = try? await model.app.core.runInBackground { try $0.suggestNextSeries(tracker: tracker, series: series) }
        }
        .modifier(TransitionBackground(model: model))
    }

    private func cardContent(_ from: ReaderChapter?, _ to: ReaderChapter?, _ before: Chapter?, _ after: Chapter?) -> some View {
        VStack(spacing: 20) {
            if let before { chapterInfo(from == nil || from?.isReady == false ? T.reader.previous : T.reader.finished, before, from) }
            // parity: reader.comments
            if let from, from.isReady {
                let sites = model.app.chapterComments
                FlowLayout(spacing: 8, isCentered: true) {
                    ForEach(sites, id: \.id) { site in
                        Button { model.openComments = CommentsPresentation(site, from.chapter, of: model.item.id) } label: {
                            HStack(spacing: 8) {
                                if sites.count == 1 { Label(T.reader.comments, systemImage: "bubble") }
                                ProviderIcon(provider: site, size: 20)
                                if sites.count > 1 { Text(site.name) }
                            }
                        }
                        .accessibilityLabel(T.comments.onProvider(name: site.name))
                    }
                }
                .buttonStyle(.bordered).buttonBorderShape(.capsule)
            }
            if let before, let after, case let missing = model.missingChapterCount(from: before, to: after), missing > 0 {
                Label(T.reader.missingHere(missing), systemImage: "exclamationmark.triangle")
                    .font(.footnote.weight(.semibold)).foregroundStyle(.orange)
            }
            // parity: reader.other-group
            if hasGroupChanged(previousGroup: from?.sourceChapter?.group, group: to?.sourceChapter?.group) { Label(T.reader.anotherGroup, systemImage: "person.2").font(.footnote.weight(.semibold)) }
            if let after {
                chapterInfo(T.reader.next, after, to)
            } else {
                Text(T.reader.thatWasTheNewestChapter).opacity(0.7)
                // parity: reader.next-expected
                if let expectedRelease { Text(expectedRelease).font(.subheadline).opacity(0.7) }
                if let last = model.completionChapter, model.libraryEntry?.tracking.status != .completed {
                    Button(T.follow.complete, systemImage: TrackingStatus.completed.symbol) { model.answerPrompt(.complete, after: last) }.buttonStyle(.borderedProminent).buttonBorderShape(.capsule)
                }
                if let from {
                    ScoreButtons(model: model, last: from.chapter)
                    // parity: reader.next-series
                    if let nextSeries {
                        Button {
                            model.nextSeries = nextSeries.item
                            model.wantsClose = true
                        } label: { Label(nextSeries.label, systemImage: "book").lineLimit(2) }
                        .buttonStyle(.bordered).buttonBorderShape(.capsule)
                    }
                }
                Button(T.reader.backToSeries) { model.showSeries() }.buttonStyle(.bordered).buttonBorderShape(.capsule)
            }
        }
        .multilineTextAlignment(.center)
        .padding(24)
    }

    private func chapterInfo(_ label: String, _ chapter: Chapter, _ readerChapter: ReaderChapter?) -> some View {
        VStack(spacing: 4) {
            Text(label).font(.subheadline).opacity(0.7)
            Text(chapter.name).font(.title3.bold())
            if let title = model.title(of: chapter) { Text(title).font(.footnote).opacity(0.7).lineLimit(2) }
            switch readerChapter?.state {
            case .loading?: ProgressView().padding(.top, 6)
            case .failed(let error)?:
                Text(error.short).font(.footnote).opacity(0.7)
                Button(error.check == nil ? T.common.tryAgain : T.common.openCheck) { readerChapter.map { retry($0, error) } }.buttonStyle(.bordered)
            case .unmatched?:
                Button((readerChapter?.link).map { T.reader.findOn(source: $0.sourceName) } ?? T.reader.findOnSource) { model.chapterToMatch = readerChapter }.buttonStyle(.bordered)
            case .ready?:
                if let group = readerChapter?.sourceChapter?.group { Text(group).font(.caption).opacity(0.7) }
            case nil: EmptyView()
            }
        }
    }
    private func retry(_ chapter: ReaderChapter, _ error: CoreError) {
        Task {
            await SiteCheck.shared.open(error.check)
            model.retry(chapter)
        }
    }
}

/// Fills the space between the pages. It uses the same tap zones and colors as they do.
private struct TransitionBackground: ViewModifier {
    let model: ReaderModel

    func body(content: Content) -> some View {
        content
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .contentShape(.rect)
            // The tap zones apply to the screen, and this view can be anywhere on it in a long strip.
            .onTapGesture(coordinateSpace: .global) { point in
                let size = (model.viewer as? UIView)?.window?.bounds.size ?? UIScreen.main.bounds.size
                let tap = ReaderInput.tap(x: point.x / max(size.width, 1), y: point.y / max(size.height, 1))
                if let action = model.options.inputAction(input: tap, state: model.state) { model.perform(action) }
            }
            .foregroundStyle(textColor)
            // The color filters are meant for pages, so this reverts their inversion.
            .inverted(model.options.invertsAll())
    }
    private var textColor: Color {
        switch model.options.background {
        case .white: .black
        case .system: .primary
        case .black, .gray: .white
        case .page: model.displayedPaperColor.map { $0.isLight ? .black : .white } ?? .white
        }
    }
}

/// Buttons for the score and the status at the end of a series.
private struct ScoreButtons: View {
    let model: ReaderModel
    /// The chapter that was just read.
    let last: Chapter

    var body: some View {
        if model.canBeAdded {
            Button(T.lists.addToLibrary, systemImage: "plus") { model.addToLibrary(last) }.buttonStyle(.bordered).buttonBorderShape(.capsule)
        }
        if let entry = model.libraryEntry, case let tracking = entry.tracking, let options = model.tracking {
            HStack(spacing: Sizes.gap) {
                if let scale = options.score {
                    Menu {
                        Picker(T.reader.score, selection: Binding(get: { tracking.score }, set: { new in model.updateTracking { $0.score = new } })) {
                            Text(T.reader.noScore).tag(Double?.none)
                            ForEach(scale.choices(current: tracking.score), id: \.self) { Text(score($0)).tag(Double?.some($0)) }
                        }
                    } label: {
                        Label(tracking.score.map(score) ?? T.reader.score, systemImage: tracking.score == nil ? "star" : "star.fill")
                    }
                }
                Menu {
                    Picker(T.reader.status, selection: Binding(get: { tracking.status }, set: { new in model.updateTracking { $0 = $0.withStatus(status: new, item: entry.item) } })) {
                        ForEach(options.statuses, id: \.self) { Label(Texts.observed($0.label()), systemImage: $0.symbol).tag($0) }
                    }
                } label: {
                    Label(Texts.observed(tracking.status.label()), systemImage: tracking.status.symbol)
                }
            }
            .buttonStyle(.bordered).buttonBorderShape(.capsule)
        }
    }
}

/// The error of a chapter that doesn't load.
struct ChapterErrorView: View {
    let model: ReaderModel
    let chapter: ReaderChapter
    let error: CoreError

    var body: some View {
        VStack(spacing: 12) {
            ErrorView(error: error) { model.retry(chapter) }
            if model.links.count > 1 {
                Menu(T.reader.tryAnotherSource) {
                    ForEach(model.links, id: \.self) { link in Button(link.sourceName) { model.switchSource(to: link) } }
                }
                .buttonStyle(.bordered)
            }
        }
        .padding(.vertical, 80)
    }
}

struct UnmatchedChapterView: View {
    let model: ReaderModel
    let chapter: ReaderChapter

    var body: some View {
        ContentUnavailableView {
            Label(T.reader.whichChapterIsIt, systemImage: "questionmark.circle")
        } description: {
            Text(chapter.link.map { T.reader.nothingClear(chapter: chapter.chapter.name, source: $0.sourceName) } ?? T.reader.nothingClearOnSource(chapter: chapter.chapter.name))
        } actions: {
            Button(T.reader.chooseChapter) { model.chapterToMatch = chapter }.buttonStyle(.bordered)
        }
    }
}
