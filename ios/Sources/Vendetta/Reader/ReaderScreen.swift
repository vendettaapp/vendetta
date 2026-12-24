import SwiftUI
import VendettaCore

// parity: reader.bookmark, reader.close, reader.keyboard
struct ReaderScreen: View {
    let model: ReaderModel
    @State private var sheet: ReaderSheet?
    /// The page that the slider and the strip above it are at, while that is open.
    @State private var scrub: Int?
    @Environment(AppSettings.self) private var settings
    @Environment(\.dismiss) private var dismiss
    @Environment(\.scenePhase) private var phase
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        let options = model.options
        ZStack {
            backdrop(options).ignoresSafeArea().animation(reduceMotion ? nil : .easeInOut(duration: 0.3), value: model.paper)
            switch model.current.state {
            case .loading: ProgressView().tint(.gray)
            case .failed(let error): Trouble(model: model, chapter: model.current, error: error)
            case .unsure: Unsure(model: model, chapter: model.current)
            case .ready: pages(options).ignoresSafeArea()
            }
            if options.dim > 0 { Color.black.opacity(options.dim).ignoresSafeArea().allowsHitTesting(false) }
            if isReading, options.showsPageNumber || options.showsClock, !model.showsControls { status(options) }
            if model.isAutomatic, !model.showsControls { AutomaticBar(model: model) }
            // What is left of the screen closes the strip, and does nothing else.
            if scrub != nil { Color.clear.contentShape(.rect).ignoresSafeArea().onTapGesture { scrub = nil }.accessibilityLabel(T.reader.closePages) }
            // Always there, because taking them away while a finger moves the pages skips the fading.
            let showsControls = model.showsControls || !isReading
            controls.opacity(showsControls ? 1 : 0).allowsHitTesting(showsControls).accessibilityHidden(!showsControls)
            shortcuts
        }
        .animation(reduceMotion ? nil : .easeInOut(duration: 0.2), value: model.showsControls)
        .animation(reduceMotion ? nil : .snappy, value: scrub == nil)
        .onChange(of: scrub) { _, page in
            guard let page, page != model.page else { return }
            if settings.vibrates { UISelectionFeedbackGenerator().selectionChanged() }
            model.skim(to: page)
        }
        .onChange(of: model.current.id) { scrub = nil }
        .onChange(of: sheet == nil) { scrub = nil }
        .onChange(of: model.showsControls) { if !model.showsControls { scrub = nil } }
        .preferredColorScheme(options.backdrop == .system ? nil : .dark)
        .environment(\.palette, Palette())
        .statusBarHidden(isReading && !model.showsControls)
        .persistentSystemOverlays(isReading && !model.showsControls ? .hidden : .automatic)
        .onChange(of: options, initial: true) { old, new in
            UIApplication.shared.isIdleTimerDisabled = new.keepsAwake && !model.isAsleep
            if old.rotation != new.rotation || new.rotation != .free { Orientation.allow(new.rotation) }
            // Colours lie over the pages, so those stay as they are.
            if old.forPages() != new.forPages() || (old.ahead, old.aheadOnMobile) != (new.ahead, new.aheadOnMobile) { model.pager?.reload() }
        }
        .onChange(of: model.isAsleep) { UIApplication.shared.isIdleTimerDisabled = options.keepsAwake && !model.isAsleep }
        .onChange(of: model.mode) { model.isAutomatic = false }
        .onChange(of: model.wantsClose) { dismiss() }
        .onChange(of: phase) { phase == .active ? model.resume() : model.remember() }
        .onReceive(NotificationCenter.default.publisher(for: Connection.isBack)) { _ in model.loadFailedPages() }
        .onDisappear {
            UIApplication.shared.isIdleTimerDisabled = false
            Orientation.allow(.free)
            UIDevice.current.isBatteryMonitoringEnabled = false
            model.close()
        }
        // Controls are there to find them, and then out of the way.
        .task(id: model.visit) {
            guard isReading else { return }
            try? await Task.sleep(for: .seconds(2.5))
            if !Task.isCancelled, scrub == nil, sheet == nil, !UIAccessibility.isVoiceOverRunning { model.showsControls = false }
        }
        .sheet(item: $sheet) { sheet in
            switch sheet {
            case .settings: ReaderSettingsSheet(model: model)
            case .chapters: ReaderChapterList(model: model)
            case .pages: PageGrid(model: model)
            }
        }
        .sheet(item: Binding(get: { model.commented }, set: { model.commented = $0 })) { CommentsSheet(page: $0.page) }
        .sheet(item: Binding(get: { model.choosing }, set: { model.choosing = $0 })) { ChapterPicker(model: model, chapter: $0) }
        .modifier(PageMenu(model: model))
    }

    private var isReading: Bool { model.current.isReady }

    private func backdrop(_ options: ReaderOptions) -> Color {
        switch options.backdrop {
        case .black: .black
        case .gray: Color(white: 0.17)
        case .white: .white
        case .system: Color(.systemBackground)
        case .page: model.paper.map(Color.init(uiColor:)) ?? .black
        }
    }

    private func pages(_ options: ReaderOptions) -> some View {
        Group {
            if model.mode.isStrip() { StripPages(model: model) } else { PagedPages(model: model) }
        }
        .id("\(model.visit) \(model.mode)")
        .modifier(Colours(options: options))
    }

    // parity: reader.clock
    private func status(_ options: ReaderOptions) -> some View {
        TimelineView(.everyMinute) { time in
            let page = options.showsPageNumber && !model.isAtTurn ? "\(model.page + 1) / \(model.current.pages.count)" : nil
            let clock = options.showsClock ? time.date.text(date: .omitted, time: .shortened) : nil
            let level = options.showsClock ? UIDevice.current.batteryLevel : -1
            let text = [page, clock, level < 0 ? nil : Double(level).formatted(.percent.precision(.fractionLength(0)).locale(Texts.locale))].compactMap(\.self).joined(separator: "  ·  ")
            if !text.isEmpty { pill(text) }
        }
        .onChange(of: options.showsClock, initial: true) { UIDevice.current.isBatteryMonitoringEnabled = options.showsClock }
    }
    private func pill(_ text: String) -> some View {
        Text(text)
            .font(.caption2.monospacedDigit().weight(.semibold))
            .foregroundStyle(.white)
            .padding(.horizontal, 8).padding(.vertical, 3)
            .background(.black.opacity(0.45), in: .capsule)
            .frame(maxHeight: .infinity, alignment: .bottom)
            .padding(.bottom, 4)
            .ignoresSafeArea(edges: .bottom)
            .allowsHitTesting(false)
            .accessibilityHidden(true)
    }

    /// For keyboards.
    private var shortcuts: some View {
        let forward = model.mode == .rightToLeft ? -1 : 1
        return Group {
            Button(T.reader.right) { model.turn(forward) }.keyboardShortcut(.rightArrow, modifiers: [])
            Button(T.reader.left) { model.turn(-forward) }.keyboardShortcut(.leftArrow, modifiers: [])
            Button(T.reader.down) { model.turn(1) }.keyboardShortcut(.downArrow, modifiers: [])
            Button(T.reader.up) { model.turn(-1) }.keyboardShortcut(.upArrow, modifiers: [])
            Button(T.reader.on) { model.turn(1) }.keyboardShortcut(.space, modifiers: [])
            Button(T.common.close) { dismiss() }.keyboardShortcut(.escape, modifiers: [])
        }
        .opacity(0)
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }

    // MARK: Controls

    private var controls: some View {
        VStack(spacing: 0) {
            HStack(spacing: 12) {
                round(T.common.close, "xmark") { dismiss() }
                Button { sheet = .chapters } label: {
                    VStack(spacing: 0) {
                        Text(model.current.chapter.name).font(.subheadline.weight(.semibold))
                        Text(model.item.title).font(.caption).opacity(0.75)
                    }
                    .lineLimit(1)
                    .padding(.horizontal, Sizes.margin)
                    .frame(minHeight: 44)
                    .pillOverPage()
                }
                .buttonStyle(.plain)
                .accessibilityHint(T.reader.showsAllChapters)
                .frame(maxWidth: .infinity)
                menu
            }
            .padding(.horizontal, Sizes.margin)
            .padding(.vertical, 8)
            .background(alignment: .top) { shade(.top) }
            Spacer()
            if isReading { bottom }
        }
        .foregroundStyle(.white)
        .environment(\.colorScheme, .dark)
    }

    /// What isn't a button at the bottom, and what is needed less often.
    private var menu: some View {
        let others = ReaderButton.allCases.filter { !model.options.buttons.contains($0) && isUseful($0) }
        return Menu {
            ForEach(others, id: \.self) { ReaderAction(button: $0, model: model, sheet: $sheet, isInMenu: true) }
            if model.hasPairs, !model.mode.isStrip(), !model.isAtTurn { Button(T.reader.shiftPairsByOne, systemImage: "rectangle.righthalf.inset.filled.arrow.right") { model.shiftPairs() } }
            if model.current.lookup != nil {
                Button(T.reader.wrongChapter, systemImage: "list.bullet") { model.choosing = model.current }
            }
            SwiftUI.Section {
                if let address = model.address { Link(destination: address) { Label(T.reader.openWebsite, systemImage: "safari") } }
                // The series, or that it is 18+, can be why it is on.
                Toggle(T.reader.privateReading, systemImage: "eye.slash", isOn: Binding(get: { model.isPrivate }, set: { settings.options.isPrivate = $0 }))
                    .disabled(model.isPrivate && !settings.isPrivate)
            }
        } label: { RoundLabel(symbol: "ellipsis") }
        .accessibilityLabel(T.common.more)
    }
    /// Buttons keep their place when there is nothing to do for them. A menu doesn't have to.
    private func isUseful(_ button: ReaderButton) -> Bool {
        switch button {
        case .pages, .automatic: isReading
        case .source: model.links.count > 1
        case .comments: !model.app.chapterComments.isEmpty
        case .share: model.address != nil
        default: true
        }
    }

    private var bottom: some View {
        let last = max(model.current.pages.count - 1, 1)
        let shown = min(scrub ?? model.page, model.current.pages.count - 1)
        let (next, previous) = (model.next(after: model.current.chapter), model.previous(before: model.current.chapter))
        return VStack(spacing: 12) {
            if let origin = model.origin, !model.isAtOrigin {
                Button { scrub = nil; model.goBack() } label: {
                    Label(origin.chapter.id == model.current.id ? T.reader.backToPage(number: origin.page + 1) : T.reader.backTo(chapter: origin.chapter.name), systemImage: "arrow.uturn.backward")
                        .font(.footnote.weight(.semibold)).padding(.horizontal, 14).frame(minHeight: Sizes.chip).pillOverPage()
                }
                .buttonStyle(.plain)
            }
            if scrub != nil {
                PageStrip(model: model, index: $scrub).padding(.horizontal, -Sizes.margin).transition(.opacity)
                    .environment(\.layoutDirection, model.mode == .rightToLeft ? .rightToLeft : .leftToRight)
            }
            HStack(spacing: 12) {
                round(T.reader.previousChapter, "backward.end.fill") { previous.map(model.open) }.disabled(previous == nil)
                VStack(spacing: 2) {
                    Slider(value: Binding(get: { Double(min(shown, last)) }, set: { scrub = Int($0) }), in: 0...Double(last), step: 1)
                        .tint(.white)
                        .accessibilityLabel(T.reader.page2)
                        .accessibilityValue(T.counts.of(number: shown + 1, total: model.current.pages.count))
                        .disabled(model.current.pages.count < 2)
                    Text(T.counts.of(number: shown + 1, total: model.current.pages.count)).font(.caption.monospacedDigit().weight(.semibold))
                        .shadow(color: .black, radius: 3).environment(\.layoutDirection, .leftToRight)
                        // The strip says it already.
                        .opacity(scrub == nil ? 1 : 0)
                }
                round(T.reader.nextChapter, "forward.end.fill") { next.map(model.open) }.disabled(next == nil)
            }
            // Forward is to the left, so the whole bar is.
            .environment(\.layoutDirection, model.mode == .rightToLeft ? .rightToLeft : .leftToRight)
            HStack(spacing: 12) {
                ForEach(model.options.buttons, id: \.self) { ReaderAction(button: $0, model: model, sheet: $sheet, isInMenu: false).disabled(!isUseful($0)) }
            }
        }
        .padding(.horizontal, Sizes.margin)
        .padding(.top, 20)
        .padding(.bottom, 4)
        .background(alignment: .bottom) { shade(.bottom) }
    }

    private func round(_ name: String, _ symbol: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            RoundLabel(symbol: symbol)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(name)
    }

    private func shade(_ edge: Edge) -> some View {
        LinearGradient(colors: [.black.opacity(0.75), .clear], startPoint: edge == .top ? .top : .bottom, endPoint: edge == .top ? .bottom : .top)
            .padding(edge == .top ? .bottom : .top, -24)
            .ignoresSafeArea()
            .allowsHitTesting(false)
    }
}
