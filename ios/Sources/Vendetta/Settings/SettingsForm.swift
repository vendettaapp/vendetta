import SwiftUI
import VendettaCore

/// Settings as the core describes them, so that both platforms have the same ones in the same order.
// parity: settings.general, settings.appearance, settings.library, library.category-new-chapters
struct SettingsForm<First: View, More: View>: View {
    let kind: SettingsKind
    /// Whose settings they are, unless it is the one in use.
    var tracker: Tracker?
    /// To show right away, when it was searched for.
    var row: String?
    /// What each app adds above and below by itself.
    @ViewBuilder let first: First
    @ViewBuilder let more: More
    @Environment(\.palette) private var palette
    @State private var highlightedRow: String?
    @Environment(AppSettings.self) private var settings
    @State private var error: CoreError?
    @State private var cachedForm = Memoized<FormKey, [FormSection]>()
    @Environment(AppModel.self) private var app
    @Environment(\.cropByHand) private var cropByHand

    var body: some View {
        ScrollViewReader { proxy in
            form.task {
                guard let row, highlightedRow == nil else { return }
                proxy.scrollTo(row, anchor: .center)
                highlightedRow = row
                try? await Task.sleep(for: .seconds(1.2))
                withAnimation(.easeOut(duration: 0.6)) { highlightedRow = "" }
            }
        }
        .alert(for: $error)
    }

    private var form: some View {
        ThemedForm {
            first
            ForEach(sections, id: \.key) { section in
                SwiftUI.Section {
                    ForEach(section.rows, id: \.id) { row in
                        SettingsRow(row: row, tracker: effectiveTracker, kind: kind) { change(row.id, $0) }.disabled(!row.isEnabled)
                            .listRowBackground(palette.group.overlay(palette.link.opacity(highlightedRow == row.id ? 0.25 : 0)))
                            .id(row.id)
                    }
                } header: {
                    if let title = section.title { Text(title).muted() }
                } footer: {
                    if let footer = section.footer { Text(footer).muted() }
                }
            }
            more
        }
    }

    private var effectiveTracker: Tracker? { tracker ?? app.tracker }
    /// The form comes from the core, which can't say when it changes.
    private var sections: [FormSection] {
        cachedForm.value(for: FormKey(kind: kind, tracker: effectiveTracker?.id, settings: settings.revision, reader: ReaderSettings.shared.revision, library: effectiveTracker.flatMap(app.library(of:))?.revision)) {
            switch kind {
            case .page(let page): app.core.logErrors { try $0.settingsForm(page: page, tracker: effectiveTracker?.id, lock: AppLock.authenticationName) } ?? []
            case .reader(let scope, let usual, let part, let reading): app.core.logErrors { try $0.readerForm(scope: scope, usual: usual, part: part, reading: reading) } ?? []
            case .category(let name): effectiveTracker.flatMap { tracker in app.core.logErrors { try $0.categoryForm(tracker: tracker.id, name: name) } } ?? []
            }
        }
    }

    private func change(_ id: String, _ value: FormValue) {
        if id == "cropByHand" {
            cropByHand?()
            return
        }
        guard case .page = kind else { return apply(id, value) }
        switch settingRequirement(id: id, value: value) {
        case .nothing: apply(id, value)
        case .notifications:
            Task {
                do {
                    try await Notifications.shared.requestPermission()
                    apply(id, value)
                } catch { self.error = error.core }
            }
        case .authentication(let reason, let needsLock):
            // Without a passcode there is nothing to ask when the lock is turned off.
            if !AppLock.hasPasscode, !needsLock { return apply(id, value) }
            if needsLock, !AppLock.shared.canLock() { return }
            Task { if await AppLock.shared.authenticate(reason) { apply(id, value) } }
        }
    }
    private func apply(_ id: String, _ value: FormValue) {
        do {
            switch (kind, value) {
            case (.page, _):
                try app.applySettingChange(app.core.changeSetting(id: id, value: value, tracker: effectiveTracker?.id))
                settings.reload()
            case (.reader(let scope, _, _, _), .number): ReaderSettings.shared.slide(id, to: value, for: scope) { error = $0 }
            case (.reader(let scope, _, _, _), _):
                try app.core.changeReader(scope: scope, id: id, value: value)
                ReaderSettings.shared.reload()
            case (.category(let name), _):
                effectiveTracker.flatMap(app.library(of:))?.changeCategory(name, id: id, value: value)
                settings.reload()
            }
        } catch { self.error = error.core }
    }
}

private struct FormKey: Equatable {
    let kind: SettingsKind
    let tracker: String?
    let settings: Int
    let reader: Int
    let library: Int?
}
enum SettingsKind: Equatable {
    case page(SettingsPage)
    /// `usual` is what Automatic stands for, or the mode being read in, and `reading` the series on the screen.
    case reader(ReaderScope, usual: ReaderMode, part: ReaderSettingsPage, reading: ReaderScope? = nil)
    /// The name of a category.
    case category(String)

    /// Another page of the reader's settings, for the same series.
    func at(_ part: ReaderSettingsPage) -> SettingsKind {
        guard case .reader(let scope, let usual, _, let reading) = self else { return self }
        return .reader(scope, usual: usual, part: part, reading: reading)
    }
}
extension SettingsForm where First == EmptyView {
    init(kind: SettingsKind, row: String? = nil, @ViewBuilder more: () -> More) { self.init(kind: kind, row: row, first: {}, more: more) }
}
extension SettingsForm where First == EmptyView, More == EmptyView {
    init(kind: SettingsKind, row: String? = nil) { self.init(kind: kind, row: row, first: {}, more: {}) }
}

private extension FormSection {
    /// Stays while other sections come and go.
    var key: String { rows.first?.id ?? title ?? "" }
}

/// Rounds the height up to whole points. Otherwise the background of the list shows as a thin line between this row and the next one.
private struct WholeHeight: Layout {
    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let size = subviews[0].sizeThatFits(proposal)
        return CGSize(width: size.width, height: size.height.rounded(.up))
    }
    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        subviews[0].place(at: bounds.origin, proposal: ProposedViewSize(bounds.size))
    }
}

// parity: reader.tap-zones
private struct SettingsRow: View {
    let row: FormRow
    let tracker: Tracker?
    let kind: SettingsKind
    let change: (FormValue) -> Void
    @State private var confirmsAction = false
    @Environment(AppModel.self) private var app

    var body: some View {
        if let note = row.note {
            VStack(alignment: .leading, spacing: 6) {
                setting
                Text(note).font(.footnote).muted()
            }
        } else {
            setting
        }
    }
    @ViewBuilder private var setting: some View {
        if case .choice(let value, let options) = row.control, options.first?.illustration != nil {
            WholeHeight {
                VStack(alignment: .leading, spacing: 12) {
                    label
                    IllustrationPicker(value: value, options: options) { change(.text(text: $0)) }
                }
                .padding(.vertical, 6)
            }
        } else {
            // The menu behind the name is part of the switch or slider for VoiceOver, which can't open it there.
            control.accessibilityActions { if row.isOverridden { Button(T.settings.useTheSettingForAll) { change(.default) } } }
        }
    }

    @ViewBuilder private var label: some View {
        if let symbol = row.symbol {
            Label { name } icon: { Image(systemName: symbol).foregroundStyle(row.isEnabled ? AnyShapeStyle(.tint) : AnyShapeStyle(.tertiary)) }
        } else {
            name
        }
    }

    /// The name, and behind it a menu if the series has its own setting, which can go back to what all use. There, no control moves under the
    /// finger that changes it.
    @ViewBuilder private var name: some View {
        // Always the same views, or the control would be made anew.
        if row.canOverride {
            HStack(spacing: 0) {
                Text(row.label)
                Menu {
                    Button(T.settings.useTheSettingForAll, systemImage: "arrow.uturn.backward") { change(.default) }
                } label: { Image(systemName: "ellipsis").fontWeight(.semibold).frame(width: 36, height: 34).contentShape(.rect) }
                    .accessibilityLabel(T.settings.onlyThisSeries(setting: row.label))
                    .buttonStyle(.borderless)
                    // Large enough to tap, without making the row taller.
                    .padding(.vertical, -8)
                    .frame(width: row.isOverridden ? nil : 0)
                    .opacity(row.isOverridden ? 1 : 0).disabled(!row.isOverridden).accessibilityHidden(!row.isOverridden)
            }
        } else {
            Text(row.label)
        }
    }

    @ViewBuilder private var control: some View {
        switch row.control {
        case .switch(let on, let question):
            Toggle(isOn: Binding(get: { on }, set: { if $0, question != nil { confirmsAction = true } else { change(.toggle(isOn: $0)) } })) { label }
                .alert(question?.title ?? "", isPresented: $confirmsAction) {
                    Button(question?.button ?? "") { change(.toggle(isOn: true)) }
                    Button(T.common.cancel, role: .cancel) {}
                } message: { Text(question?.message ?? "") }
        case .choice(let value, let options):
            ChoiceRow(value: value, options: options.map { ($0.value, $0.label) }, name: row.label, change: { change(.text(text: $0)) }) { label }
        case .slider(let value, let min, let max, let step, let text):
            SliderRow(name: row.label, symbol: row.symbol, hasMenu: row.canOverride && row.isOverridden, text: text, value: value, range: min...max, step: step, change: { change(.number(number: $0)) }) { label }
        case .stepper(let value, let min, let max):
            Stepper(value: Binding(get: { Int(value) }, set: { change(.number(number: Double($0))) }), in: Int(min)...Int(max)) { label }
        case .color(let value):
            ColorPicker(selection: Binding(get: { Color(hex: value) ?? .blue }, set: { change(.text(text: $0.hex)) }), supportsOpacity: false) { label }
        case .action(let destructive, let question):
            Button(role: destructive ? .destructive : nil) { if question == nil { change(.toggle(isOn: true)) } else { confirmsAction = true } } label: { Text(row.label) }
                .confirmationDialog(question?.title ?? "", isPresented: $confirmsAction, titleVisibility: .visible) {
                    Button(question?.button ?? "", role: destructive ? .destructive : nil) { change(.toggle(isOn: true)) }
                } message: {
                    if let message = question?.message, !message.isEmpty { Text(message) }
                }
        case .page(let part):
            NavigationLink {
                SettingsForm(kind: kind.at(part)).navigationTitle(Texts.observed(part.label())).navigationBarTitleDisplayMode(.inline)
            } label: { label }
        case .link(let destination, let detail):
            NavigationLink { screen(destination) } label: {
                if let detail { LabeledContent { Text(detail) } label: { label } } else { label }
            }
        }
    }

    @ViewBuilder
    private func screen(_ link: SettingsLink) -> some View {
        switch link {
        case .themes: if let tracker { ThemesScreen(tracker: tracker) }
        case .tabs: if let tracker { TabBarScreen(tracker: tracker) }
        case .pages:
            if let tracker {
                if tracker.tabs.count == 1 { EditPageScreen(tracker: tracker, ref: tracker.tabs[0].page) } else { PagesScreen(tracker: tracker) }
            }
        case .genreColors: if let tracker { GenreColorsScreen(tracker: tracker) }
        case .categories: if let tracker, let library = app.library(of: tracker) { CategoriesScreen(library: library) }
        case .groups: if let tracker { GroupsScreen(tracker: tracker) }
        case .hiddenPages: HiddenPagesScreen()
        case .inpainting: InpaintingScreen()
        case .readerButtons: ReaderButtonsScreen()
        case .pageTapZones: TapZonesScreen(isStrip: false)
        case .longStripTapZones: TapZonesScreen(isStrip: true)
        case .appIcon: AppIconScreen()
        // The core only offers it on Android.
        case .eink: SettingsForm(kind: .page(.eink))
        case .customLinks: CustomLinksScreen()
        case .recentChanges: RecentChangesScreen()
        case .activity: ActivityScreen()
        case .lastChecks: LastChecksScreen()
        case .silentSeries: if let tracker { SilentSeriesScreen(tracker: tracker) }
        case .log: LogScreen()
        case .logServer: LogServerScreen()
        case .ignoredSeries: if let tracker { HiddenSeriesScreen(tracker: tracker) }
        }
    }
}
