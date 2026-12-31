import SwiftUI
import VendettaCore

// parity: reader.bookmark, reader.close, reader.keyboard
struct ReaderScreen: View {
    let model: ReaderModel
    @State private var sheet: ReaderSheet?
    /// The page of the slider and the thumbnails. Nil while the thumbnails are closed.
    @State private var scrubbedPage: Int?
    /// The tap zones when the settings were opened, and the new ones to show after a change.
    @State private var zonesBefore: VendettaCore.Illustration?
    @State private var zones: VendettaCore.Illustration?
    @Environment(AppSettings.self) private var settings
    @Environment(\.dismiss) private var dismiss
    @Environment(\.scenePhase) private var phase
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        let options = model.options
        layers(options)
        // Otherwise VoiceOver would stay on the pages under a sheet of half the height.
        .accessibilityHidden(hasSheet)
        .accessibilityAction(.escape) { model.hasOverlay ? model.closeOverlay() : dismiss() }
        .animation(reduceMotion ? nil : .easeInOut(duration: 0.2), value: model.showsControls)
        .animation(reduceMotion ? nil : .snappy, value: scrubbedPage == nil)
        .onChange(of: scrubbedPage) { _, page in
            guard let page, page != model.page else { return }
            if settings.vibrates { UISelectionFeedbackGenerator().selectionChanged() }
            model.scrub(to: page)
        }
        .onChange(of: model.current.id) { scrubbedPage = nil }
        .onChange(of: sheet == nil) {
            scrubbedPage = nil
            // The hidden pages can be edited from the settings.
            if sheet == nil { model.updateHiddenParts() }
            // parity: reader.shows-zones
            let newZones = options.tapZonesIllustration(mode: model.mode)
            if sheet == .settings { zonesBefore = newZones } else if let before = zonesBefore {
                zonesBefore = nil
                if before != newZones { zones = newZones }
            }
        }
        .task(id: zones == nil) {
            try? await Task.sleep(for: .seconds(3))
            if !Task.isCancelled { zones = nil }
        }
        .onChange(of: model.app.undoCount) {
            model.updateHistory()
            model.updateHiddenParts()
        }
        // The download of the inpainting model can end after the settings are closed.
        .onChange(of: Inpainting.isReady) { model.updateHiddenParts() }
        .onChange(of: model.showsControls) { if !model.showsControls { scrubbedPage = nil } }
        .preferredColorScheme(options.background == .system ? nil : .dark)
        .environment(\.palette, Palette())
        .statusBarHidden(isReading && !model.showsControls || model.eraseDraft != nil || model.pageCrop != nil || model.comparison != nil)
        .persistentSystemOverlays(isReading && !model.showsControls ? .hidden : .automatic)
        .onChange(of: options, initial: true) { old, new in
            if old.rotation != new.rotation || new.rotation != .free { Orientation.allow(new.rotation) }
            model.updateRebuilding()
            // Colors are filters over the pages, so they need no reload.
            if old.pageLayoutOptions() != new.pageLayoutOptions() || (old.preloadPageCount, old.preloadsOnMobileData) != (new.preloadPageCount, new.preloadsOnMobileData) { model.viewer?.reload() }
        }
        .modifier(ScreenBrightness(brightness: options.customBrightness ? options.brightness : nil))
        .onChange(of: keepsScreenOn, initial: true) { UIApplication.shared.isIdleTimerDisabled = keepsScreenOn }
        .task(id: "\(options.screenTimeout) \(model.isIdle)") { await model.waitForIdle() }
        .task(id: phase) {
            while !Task.isCancelled {
                ReaderSettings.shared.updateTime()
                try? await Task.sleep(for: .seconds(60))
            }
        }
        .modifier(VolumeKeys(model: model, isOn: isReading && !model.showsControls && !hasOverlay && options.iphoneVolumeKeys != .off))
        .onChange(of: model.mode) { model.isAutomatic = false }
        .onChange(of: model.wantsClose) { dismiss() }
        .onChange(of: phase) {
            phase == .active ? model.resume() : model.saveProgress()
            // Otherwise the pages would continue in the background.
            if phase == .background, model.isAutomatic { model.isAutomaticPaused = true }
        }
        .onChange(of: AppLock.shared.isLocked) { if !AppLock.shared.isLocked { model.appUnlocked() } }
        .onReceive(NotificationCenter.default.publisher(for: Connection.reconnected)) { _ in model.connectionRestored() }
        .onReceive(NotificationCenter.default.publisher(for: UIApplication.didReceiveMemoryWarningNotification)) { _ in model.loader.clear() }
        .onDisappear {
            UIApplication.shared.isIdleTimerDisabled = false
            Orientation.allow(.free)
            model.close()
            if let next = model.nextSeries { model.app.read(next) }
        }
        // Shows the controls for a moment at the start, so that the user finds them.
        .task(id: model.reloadToken) {
            guard isReading else { return }
            try? await Task.sleep(for: .seconds(2.5))
            if !Task.isCancelled, scrubbedPage == nil, sheet == nil, !UIAccessibility.isVoiceOverRunning {
                model.hideControls()
                model.tapZonesTutorial = model.app.core.logErrors { try $0.tapZonesTutorial(options: model.options, mode: model.mode) }
                // Only one hint at a time.
                if model.tapZonesTutorial == nil { model.showEraseHint() }
            }
        }
        .sheet(item: $sheet) { sheet in
            switch sheet {
            case .settings: ReaderSettingsSheet(model: model)
            case .chapters: ReaderChapterList(model: model)
            case .pages: PageGrid(model: model)
            }
        }
        .sheet(item: Binding(get: { model.openComments }, set: { model.openComments = $0 })) { CommentsSheet(page: $0.page) }
        .sheet(item: Binding(get: { model.chapterToMatch }, set: { model.chapterToMatch = $0 })) { ChapterPicker(model: model, chapter: $0) }
        .modifier(PageMenu(model: model))
        .modifier(SheetColors())
    }

    private func layers(_ options: ReaderOptions) -> some View {
        ZStack {
            backdrop(options).ignoresSafeArea().animation(reduceMotion ? nil : .easeInOut(duration: 0.3), value: model.displayedPaperColor)
            switch model.current.state {
            case .loading: ProgressView().tint(.gray)
            case .failed(let error): ChapterErrorView(model: model, chapter: model.current, error: error)
            case .unmatched: UnmatchedChapterView(model: model, chapter: model.current)
            case .ready:
                pages(options).ignoresSafeArea()
            }
            if options.dimming > 0 { Color.black.opacity(options.dimming).ignoresSafeArea().allowsHitTesting(false) }
            if isReading, options.showsProgress, !model.showsControls { progressLine }
            if isReading, options.hasStatusLine(), !model.showsControls { statusLine(options) }
            if model.isAutomatic, !model.showsControls { AutomaticBar(model: model) }
            // A tap outside only closes the thumbnails.
            if scrubbedPage != nil { Color.clear.contentShape(.rect).ignoresSafeArea().onTapGesture { scrubbedPage = nil }.accessibilityLabel(T.reader.closePages).accessibilityAddTraits(.isButton) }
            // Never removed, as there would be no fade during a drag.
            let showsControls = model.showsControls || !isReading
            controls.opacity(showsControls ? 1 : 0).allowsHitTesting(showsControls).accessibilityHidden(!showsControls)
            shortcuts
            if let zones {
                IllustrationShapes(picture: zones).ignoresSafeArea().contentShape(.rect).transition(.opacity)
                    .gesture(DragGesture(minimumDistance: 0).onChanged { _ in self.zones = nil })
            }
            ReaderNotices(model: model)
            if let picture = model.tapZonesTutorial { TapZonesTutorial(picture: picture) { model.tapZonesTutorial = nil }.transition(.opacity) }
            if let eraseDraft = model.eraseDraft { EraseScreen(model: model, eraseDraft: eraseDraft).transition(.opacity) }
            if let pageCrop = model.pageCrop { CropScreen(model: model, pageCrop: pageCrop).transition(.opacity) }
            if let comparison = model.comparison { SourceComparisonScreen(model: model, comparison: comparison).transition(.opacity) }
        }
        .animation(reduceMotion ? nil : .easeInOut(duration: 0.2), value: model.eraseDraft?.id ?? model.pageCrop?.id)
        .animation(reduceMotion ? nil : .easeInOut(duration: 0.2), value: model.tapZonesTutorial == nil)
        .animation(reduceMotion ? nil : .easeInOut(duration: 0.2), value: model.comparison == nil)
        .animation(reduceMotion ? nil : .easeInOut(duration: 0.2), value: zones == nil)
    }

    private var isReading: Bool { model.current.isReady }
    private var keepsScreenOn: Bool { model.keepsAwake && !AppLock.shared.isLocked }
    /// Whether a sheet or another view covers the pages.
    private var hasOverlay: Bool { hasSheet || model.hasOverlay || AppLock.shared.isLocked }
    private var hasSheet: Bool { sheet != nil || model.menuPage != nil || model.openComments != nil || model.chapterToMatch != nil }

    private func backdrop(_ options: ReaderOptions) -> Color {
        switch options.background {
        case .black: .black
        case .gray: Color(white: 0.17)
        case .white: .white
        case .system: Color(.systemBackground)
        case .page: model.displayedPaperColor.map(Color.init(uiColor:)) ?? .black
        }
    }

    private func pages(_ options: ReaderOptions) -> some View {
        Group {
            if model.mode.isLongStrip() { LongStripReader(model: model) } else { PagedReader(model: model) }
        }
        .id("\(model.reloadToken) \(model.mode) \(options.showsBehindCamera)")
        .modifier(Magnifier(model: model))
        .modifier(ColorFilters(options: options))
    }

    // parity: reader.clock, reader.line
    private func statusLine(_ options: ReaderOptions) -> some View {
        TimelineView(.everyMinute) { time in
            let level = UIDevice.current.batteryLevel
            let text = options.statusLine(info: StatusLineInfo(page: UInt32(model.page), lastPage: UInt32(model.lastPage), pageCount: model.isAtTransition ? 0 : UInt32(model.current.pages.count),
                                                   chapter: model.current.chapter.name, secondsPerPage: options.showsTimeLeft ? model.secondsPerPage : nil, time: time.date.text(date: .omitted, time: .shortened),
                                                   batteryPercent: level < 0 ? nil : UInt32((level * 100).rounded())))
            if !text.isEmpty { statusPill(text, options) }
        }
    }
    // parity: reader.progress-line
    private var progressLine: some View {
        let isMirrored = model.mode == .rightToLeft
        let progress = Double(model.lastPage + 1) / Double(max(model.current.pages.count, 1))
        return Rectangle().fill(.white).scaleEffect(x: progress, anchor: isMirrored ? .trailing : .leading)
            .background(.black.opacity(0.4))
            .frame(height: 2.5)
            .frame(maxHeight: .infinity, alignment: .bottom)
            .ignoresSafeArea()
            .animation(reduceMotion ? nil : .easeOut(duration: 0.2), value: progress)
            .allowsHitTesting(false)
            .accessibilityHidden(true)
    }
    private func statusPill(_ text: String, _ options: ReaderOptions) -> some View {
        let font: Font = switch options.statusLineSize {
        case .small: .caption2
        case .medium: .footnote
        case .large: .subheadline
        }
        let (alignment, isAtEdge): (Alignment, Bool) = switch options.statusLinePosition {
        // The corners of the screen are round, so there the line stays further away from the edge.
        case .bottom: (.bottom, true)
        case .bottomLeft: (.bottomLeading, false)
        case .bottomRight: (.bottomTrailing, false)
        case .top: (.top, false)
        case .topLeft: (.topLeading, false)
        case .topRight: (.topTrailing, false)
        }
        return Text(text)
            .font(font.monospacedDigit().weight(.semibold))
            .foregroundStyle(.white)
            .lineLimit(1).minimumScaleFactor(0.7)
            .padding(.horizontal, 8).padding(.vertical, 3)
            .background(.black.opacity(0.45), in: .capsule)
            .padding(.horizontal, Sizes.margin)
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: alignment)
            .padding(.vertical, 4)
            .ignoresSafeArea(edges: isAtEdge ? .bottom : [])
            .allowsHitTesting(false)
            .accessibilityHidden(true)
    }

    /// Hidden buttons for the shortcuts of hardware keyboards.
    private var shortcuts: some View {
        Group {
            // All other keys belong to the overlay.
            if model.hasOverlay { Button(T.common.close) { model.closeOverlay() }.keyboardShortcut(.escape, modifiers: []) } else if !hasOverlay { readerShortcuts }
        }
        .opacity(0)
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
    private var readerShortcuts: some View {
        Group {
            shortcut(T.reader.right, .rightArrow, .right)
            shortcut(T.reader.left, .leftArrow, .left)
            shortcut(T.reader.down, .downArrow, .down)
            shortcut(T.reader.up, .upArrow, .up)
            shortcut(T.reader.on, .space, .space)
            shortcut(T.inputAction.controls, .return, .enter)
            shortcut(T.common.close, .escape, .escape)
            shortcut(T.inputAction.forward, .pageDown, .pageDown)
            shortcut(T.inputAction.back, .pageUp, .pageUp)
            shortcut(T.inputAction.back, .space, .pageUp, .shift)
            shortcut(T.reader.nextChapter, "n", .next)
            shortcut(T.reader.previousChapter, "p", .previous)
        }
    }

    private func shortcut(_ name: String, _ equivalent: KeyEquivalent, _ key: ReaderKey, _ modifiers: EventModifiers = []) -> some View {
        Button(name) { model.press(key) }.keyboardShortcut(equivalent, modifiers: modifiers)
    }

    // MARK: Controls

    private var controls: some View {
        VStack(spacing: 0) {
            HStack(spacing: 12) {
                roundButton(T.common.close, "xmark") { dismiss() }
                Button { sheet = .chapters } label: {
                    VStack(spacing: 0) {
                        HStack(spacing: 5) {
                            // parity: reader.private-sign
                            if model.isPrivate { Image(systemName: "eye.slash").font(.caption).accessibilityLabel(T.reader.privateReading) }
                            Text(model.current.chapter.name).font(.subheadline.weight(.semibold))
                        }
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
            .background(alignment: .top) { gradient(.top) }
            Spacer()
            if isReading { bottomControls }
        }
        .foregroundStyle(.white)
        .environment(\.colorScheme, .dark)
        // Like the bars of the system. Larger controls would overlap and cover the page.
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
    }

    /// The menu with all actions that have no button at the bottom.
    private var menu: some View {
        let menuButtons = availableButtons.filter { !model.options.buttons.contains($0) }
        return Menu {
            ForEach(menuButtons, id: \.self) { ReaderButtonView(button: $0, model: model, sheet: $sheet, isInMenu: true) }
            if model.current.lookup != nil {
                Button(T.reader.wrongChapter, systemImage: "list.bullet") { model.chapterToMatch = model.current }
            }
            SwiftUI.Section {
                if !model.isFromSeries { Button(T.downloads.openSeries, systemImage: "book", action: model.showSeries) }
                if let url = model.chapterUrl { Link(destination: url) { Label(T.reader.openWebsite, systemImage: "safari") } }
                // Private reading can also be on for the series, or because it is 18+. The switch can't turn that off.
                Toggle(T.reader.privateReading, systemImage: "eye.slash", isOn: Binding(get: { model.isPrivate }, set: { settings.options.isPrivate = $0 }))
                    .disabled(model.isPrivate && !settings.isPrivate)
            }
        } label: { RoundLabel(symbol: "ellipsis") }
        .accessibilityLabel(T.common.more)
    }
    private var availableButtons: [ReaderButton] {
        availableReaderButtons(context: ReaderContext(hasPages: isReading, sourceCount: UInt32(model.links.count), releaseCount: UInt32(model.current.releases.count), hasComments: !model.app.chapterComments.isEmpty,
                                         hasUrl: model.chapterUrl != nil, hasPairs: model.hasPairs, mode: model.mode, isAtTransition: model.isAtTransition))
    }

    private var bottomControls: some View {
        let lastPage = max(model.current.pages.count - 1, 1)
        // The slider has to reach its end when the last two pages are side by side.
        let shownPage = min(scrubbedPage ?? model.lastPage, model.current.pages.count - 1)
        let firstPage = min(scrubbedPage ?? model.page, shownPage)
        let (next, previous) = (model.next(after: model.current.chapter), model.previous(before: model.current.chapter))
        let availableButtons = availableButtons
        return VStack(spacing: 12) {
            if let position = model.returnPosition, !model.isAtReturnPosition {
                Button { scrubbedPage = nil; model.goBack() } label: {
                    Label(position.chapter.id == model.current.id ? T.reader.backToPage(number: Int(position.page) + 1) : T.reader.backTo(chapter: position.chapter.name), systemImage: "arrow.uturn.backward")
                        .font(.footnote.weight(.semibold)).padding(.horizontal, 14).frame(minHeight: Sizes.chip).pillOverPage()
                }
                .buttonStyle(.plain)
            }
            if scrubbedPage != nil {
                ThumbnailStrip(model: model, index: $scrubbedPage).padding(.horizontal, -Sizes.margin).transition(.opacity)
                    .environment(\.layoutDirection, model.mode == .rightToLeft ? .rightToLeft : .leftToRight)
            }
            HStack(spacing: 12) {
                roundButton(T.reader.previousChapter, "backward.end.fill") { previous.map(model.open) }.disabled(previous == nil)
                VStack(spacing: 0) {
                    Slider(value: Binding(get: { Double(min(shownPage, lastPage)) }, set: { scrubbedPage = Int($0) }), in: 0...Double(lastPage), step: 1)
                        .tint(.white)
                        .accessibilityLabel(T.reader.page2)
                        .accessibilityValue(T.counts.of(number: shownPage + 1, total: model.current.pages.count))
                        .disabled(model.current.pages.count < 2)
                    // In the same format as the status line.
                    Text(pageNumberText(page: UInt32(max(firstPage, 0)), lastPage: UInt32(max(shownPage, 0)), pageCount: UInt32(model.current.pages.count)))
                        .font(.caption.monospacedDigit().weight(.semibold))
                        .environment(\.layoutDirection, .leftToRight).accessibilityHidden(true)
                }
                .padding(.horizontal, 16).padding(.vertical, 5)
                // Without a background, the slider would be invisible on white pages.
                .pillOverPage(isInteractive: false)
                roundButton(T.reader.nextChapter, "forward.end.fill") { next.map(model.open) }.disabled(next == nil)
            }
            // Mirrors the bar for right to left.
            .environment(\.layoutDirection, model.mode == .rightToLeft ? .rightToLeft : .leftToRight)
            HStack(spacing: 12) {
                ForEach(model.options.buttons, id: \.self) { ReaderButtonView(button: $0, model: model, sheet: $sheet, isInMenu: false).disabled(!availableButtons.contains($0)) }
            }
        }
        .padding(.horizontal, Sizes.margin)
        .padding(.top, 20)
        .padding(.bottom, 4)
        .background(alignment: .bottom) { gradient(.bottom, isStrong: scrubbedPage != nil) }
    }

    private func roundButton(_ name: String, _ symbol: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            RoundLabel(symbol: symbol)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(name)
    }

    /// With `isStrong` it stays dark behind the page numbers of the thumbnails.
    private func gradient(_ edge: Edge, isStrong: Bool = false) -> some View {
        LinearGradient(stops: [.init(color: .black.opacity(0.75), location: isStrong ? 0.6 : 0), .init(color: .clear, location: 1)], startPoint: edge == .top ? .top : .bottom, endPoint: edge == .top ? .bottom : .top)
            .padding(edge == .top ? .bottom : .top, -24)
            .ignoresSafeArea()
            .allowsHitTesting(false)
    }
}

/// Shows the tap zones over the user's first page.
// parity: reader.lesson
private struct TapZonesTutorial: View {
    let picture: VendettaCore.Illustration
    let close: () -> Void
    @Environment(\.palette) private var palette

    var body: some View {
        ZStack {
            Color.black.opacity(0.5).ignoresSafeArea().onTapGesture(perform: close)
            VStack(spacing: 14) {
                Text(T.reader.whereToTap).font(.headline)
                IllustrationView(picture: picture, height: 190)
                Text(T.settings.blueGoesOnOrangeGoesBack).font(.subheadline).multilineTextAlignment(.center)
                Button(action: close) { Text(T.common.ok).fontWeight(.semibold).frame(maxWidth: .infinity, minHeight: 44).pill(prominent: true, palette: palette) }.buttonStyle(.plain)
            }
            .padding(24).frame(maxWidth: 320).background(.regularMaterial, in: .rect(cornerRadius: 28, style: .continuous)).padding(24)
            // Without an element around them, each button would be modal by itself, and hide the others from VoiceOver.
            .accessibilityElement(children: .contain)
            .accessibilityAddTraits(.isModal)
        }
    }
}

/// Magnifies the pages around the finger, without a change of their layout.
// parity: reader.closer
private struct Magnifier: ViewModifier {
    let model: ReaderModel
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    func body(content: Content) -> some View {
        content
            .scaleEffect(model.isMagnifying ? 2.5 : 1, anchor: UnitPoint(x: model.magnifierPoint.x, y: model.magnifierPoint.y))
            .animation(reduceMotion ? nil : .easeOut(duration: 0.2), value: model.isMagnifying)
    }
}

/// Sets the brightness of the device while the reader is in front, and restores it after that.
// parity: reader.brightness
private struct ScreenBrightness: ViewModifier {
    let brightness: Double?
    @State private var originalBrightness: CGFloat?
    @Environment(\.scenePhase) private var phase

    func body(content: Content) -> some View {
        content
            .onChange(of: brightness, initial: true, apply)
            .onChange(of: phase, apply)
            .onDisappear(perform: restore)
    }
    private func apply() {
        guard let brightness, phase == .active else { return restore() }
        if originalBrightness == nil { originalBrightness = UIScreen.main.brightness }
        UIScreen.main.brightness = brightness
    }
    private func restore() {
        if let originalBrightness { UIScreen.main.brightness = originalBrightness }
        originalBrightness = nil
    }
}

/// Gives the sheets the tracker's colors for the reader's own appearance. The reader can be dark while the app is light.
private struct SheetColors: ViewModifier {
    @Environment(AppModel.self) private var app
    @Environment(\.colorScheme) private var scheme

    func body(content: Content) -> some View {
        content.environment(\.palette, palette).tint(palette.link)
    }
    private var palette: Palette {
        guard let tracker = app.tracker else { return Palette() }
        let palette = Palette(tracker: tracker, scheme: scheme)
        // A variant the user picked is the same in light and dark.
        return palette.forcedScheme == nil || palette.forcedScheme == scheme ? palette : Palette()
    }
}
