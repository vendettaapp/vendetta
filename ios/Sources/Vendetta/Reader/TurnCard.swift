import SwiftUI
import VendettaCore

/// Before the first page, between two chapters, and after the last page.
struct TurnCard: View {
    let model: ReaderModel
    let turn: ReaderTurn

    var body: some View {
        // A side that hasn't been opened yet is still known from the tracker's list.
        let (from, to) = (model.chapter(turn.before), model.chapter(turn.after))
        let before = from?.chapter ?? to.flatMap { model.previous(before: $0.chapter) }
        let after = to?.chapter ?? from.flatMap { model.next(after: $0.chapter) }
        VStack(spacing: 20) {
                if let before { side(from == nil || from?.isReady == false ? T.reader.previous : T.reader.finished, before, from) }
                // parity: reader.comments
                if let from, from.isReady {
                    let sites = model.app.chapterComments
                    FlowLayout(spacing: 8, isCentered: true) {
                        ForEach(sites, id: \.id) { site in
                            Button { model.commented = OpenedComments(site, from.chapter, of: model.item.id) } label: {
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
                if let before, let after, case let missing = model.missing(from: before, to: after), missing > 0 {
                    Label(T.reader.missingHere(missing), systemImage: "exclamationmark.triangle")
                        .font(.footnote.weight(.semibold)).foregroundStyle(.orange)
                }
                if let after {
                    side(T.reader.next, after, to)
                } else {
                    Text(T.reader.thatWasTheNewestChapter).opacity(0.7)
                    if from != nil { ScoreButtons(model: model) }
                    Button(T.reader.backToSeries) { model.wantsClose = true }.buttonStyle(.bordered).buttonBorderShape(.capsule)
                }
            }
            .multilineTextAlignment(.center)
            .padding(24)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .contentShape(.rect)
            // Tap zones belong to the screen, and in a strip this can be anywhere on it.
            .onTapGesture(coordinateSpace: .global) { point in
                let size = (model.pager as? UIView)?.window?.bounds.size ?? UIScreen.main.bounds.size
                model.tap(x: point.x / max(size.width, 1), y: point.y / max(size.height, 1))
            }
        .foregroundStyle(ink)
    }
    private var ink: Color {
        switch model.options.backdrop {
        case .white: .black
        case .system: .primary
        case .black, .gray: .white
        case .page: model.paper.map { $0.isLight ? .black : .white } ?? .white
        }
    }

    private func side(_ label: String, _ chapter: Chapter, _ opened: ReaderChapter?) -> some View {
        VStack(spacing: 4) {
            Text(label).font(.subheadline).opacity(0.7)
            Text(chapter.name).font(.title3.bold())
            if let title = chapter.subtitle { Text(title).font(.footnote).opacity(0.7).lineLimit(2) }
            switch opened?.state {
            case .loading?: ProgressView().padding(.top, 6)
            case .failed(let error)?:
                Text(error.detail).font(.footnote).opacity(0.7)
                Button(error.check == nil ? T.common.tryAgain : T.common.openCheck) { opened.map { again($0, error) } }.buttonStyle(.bordered)
            case .unsure?:
                Button((opened?.link).map { T.reader.findOn(source: $0.sourceName) } ?? T.reader.findOnSource) { model.choosing = opened }.buttonStyle(.bordered)
            case .ready?:
                if let group = opened?.found?.group { Text(group).font(.caption).opacity(0.7) }
            case nil: EmptyView()
            }
        }
    }
    private func again(_ chapter: ReaderChapter, _ error: CoreError) {
        SiteCheck.shared.allow(error.check)
        model.retry(chapter)
    }
}

/// At the end of a series, where there is something to say about it.
private struct ScoreButtons: View {
    let model: ReaderModel
    @Environment(\.palette) private var palette

    var body: some View {
        if let tracking = model.entry?.tracking, let options = model.tracking {
            HStack(spacing: Sizes.gap) {
                if let scale = options.score {
                    Menu {
                        Picker(T.reader.score, selection: Binding(get: { tracking.score }, set: { new in model.change { $0.score = new } })) {
                            Text(T.reader.noScore).tag(Double?.none)
                            ForEach(scale.options(including: tracking.score), id: \.self) { Text(score($0)).tag(Double?.some($0)) }
                        }
                    } label: {
                        Label(tracking.score.map(score) ?? T.reader.score, systemImage: tracking.score == nil ? "star" : "star.fill")
                    }
                }
                Menu {
                    Picker(T.reader.status, selection: Binding(get: { tracking.status }, set: { new in model.change { $0.status = new } })) {
                        ForEach(options.statuses, id: \.self) { Label(Texts.said($0.label()), systemImage: $0.symbol).tag($0) }
                    }
                } label: {
                    Label(Texts.said(tracking.status.label()), systemImage: tracking.status.symbol)
                }
            }
            .buttonStyle(.bordered).buttonBorderShape(.capsule)
        }
    }
}

/// The chapter that was asked for doesn't load.
struct Trouble: View {
    let model: ReaderModel
    let chapter: ReaderChapter
    let error: CoreError

    var body: some View {
        VStack(spacing: 12) {
            ErrorView(error: error) { model.retry(chapter) }
            if model.links.count > 1 {
                Menu(T.reader.tryAnotherSource) {
                    ForEach(model.links, id: \.self) { link in Button(link.sourceName) { model.use(link) } }
                }
                .buttonStyle(.bordered)
            }
        }
        .padding(.vertical, 80)
    }
}

struct Unsure: View {
    let model: ReaderModel
    let chapter: ReaderChapter

    var body: some View {
        ContentUnavailableView {
            Label(T.reader.whichChapterIsIt, systemImage: "questionmark.circle")
        } description: {
            Text(chapter.link.map { T.reader.nothingClear(chapter: chapter.chapter.name, source: $0.sourceName) } ?? T.reader.nothingClearOnSource(chapter: chapter.chapter.name))
        } actions: {
            Button(T.reader.chooseChapter) { model.choosing = chapter }.buttonStyle(.bordered)
        }
    }
}
