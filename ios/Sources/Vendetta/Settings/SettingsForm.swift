import SwiftUI
import VendettaCore

/// Settings as the core describes them, so that both platforms have the same ones in the same order.
// parity: settings.general, settings.appearance, settings.library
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
    @State private var marked: String?
    @Environment(AppSettings.self) private var settings
    @State private var error: CoreError?
    @State private var known = Remembered<FormKey, [FormSection]>()
    @Environment(AppModel.self) private var app

    var body: some View {
        ScrollViewReader { proxy in
            form.task {
                guard let row, marked == nil else { return }
                proxy.scrollTo(row, anchor: .center)
                marked = row
                try? await Task.sleep(for: .seconds(1.2))
                withAnimation(.easeOut(duration: 0.6)) { marked = "" }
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
                        SettingsRow(row: row, tracker: owner) { change(row.id, $0) }.disabled(!row.enabled)
                            .listRowBackground(palette.group.overlay(palette.link.opacity(marked == row.id ? 0.25 : 0)))
                            .id(row.id)
                    }
                } header: {
                    if let title = section.title { Text(title) }
                } footer: {
                    if let footer = section.footer { Text(footer) }
                }
            }
            more
        }
    }

    private var owner: Tracker? { tracker ?? app.tracker }
    /// The form comes from the core, which can't say when it changes.
    private var sections: [FormSection] {
        known.value(for: FormKey(kind: kind, tracker: owner?.id, settings: settings.changes, library: owner.flatMap(app.library(of:))?.changes)) {
            switch kind {
            case .page(let page): (try? app.core.settingsForm(page: page, tracker: owner?.id, lock: AppLock.method)) ?? []
            case .reader(let series, let usual): (try? app.core.readerForm(series: series, usual: usual)) ?? []
            }
        }
    }

    private func change(_ id: String, _ value: FormValue) {
        guard case .page = kind else { return apply(id, value) }
        if id == "notifiesChapters", value == .on(on: true) {
            Task {
                do {
                    try await Notifications.shared.ask()
                    apply(id, value)
                } catch { self.error = error.core }
            }
            return
        }
        guard id == "locks" else { return apply(id, value) }
        // Turning it off is what somebody else would try.
        Task { if await AppLock.shared.ask(value == .on(on: true) ? T.settings.turnOnTheLock : T.settings.turnOffTheLock) { apply(id, value) } }
    }
    private func apply(_ id: String, _ value: FormValue) {
        do {
            switch kind {
            case .page:
                try app.changed(app.core.changeSetting(id: id, value: value, tracker: owner?.id))
            case .reader(let series, _): try app.core.changeReader(series: series, id: id, value: value)
            }
        } catch { self.error = error.core }
        settings.reload()
    }
}

private struct FormKey: Equatable {
    let kind: SettingsKind
    let tracker: String?
    let settings: Int
    let library: Int?
}
enum SettingsKind: Equatable {
    case page(SettingsPage)
    /// All series without one. `usual` is what Automatic stands for, or the mode being read in.
    case reader(series: String?, usual: ReaderMode)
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

// parity: reader.tap-zones
private struct SettingsRow: View {
    let row: FormRow
    let tracker: Tracker?
    let change: (FormValue) -> Void
    @State private var asks = false
    @Environment(AppModel.self) private var app

    var body: some View {
        if case .choice(let value, let options) = row.control, options.first?.picture != nil {
            VStack(alignment: .leading, spacing: 12) {
                withReset { label }
                PictureChoice(value: value, options: options) { change(.text(text: $0)) }
            }
            .padding(.vertical, 6)
        } else {
            withReset { control }
        }
    }

    /// Settings of one series can go back to what all use.
    @ViewBuilder private func withReset(_ content: () -> some View) -> some View {
        if row.isOwn {
            HStack(spacing: 14) {
                content().frame(maxWidth: .infinity, alignment: .leading)
                Menu {
                    Button(T.settings.useTheSettingForAll, systemImage: "arrow.uturn.backward") { change(.usual) }
                } label: { Image(systemName: "ellipsis").fontWeight(.semibold).frame(width: 28, height: 28).contentShape(.rect) }
                    .accessibilityLabel(T.settings.onlyThisSeries(setting: row.label))
            }
        } else {
            content()
        }
    }

    @ViewBuilder private var label: some View {
        if let symbol = row.symbol {
            Label { Text(row.label) } icon: { Image(systemName: symbol).foregroundStyle(row.enabled ? AnyShapeStyle(.tint) : AnyShapeStyle(.tertiary)) }
        } else {
            Text(row.label)
        }
    }

    @ViewBuilder private var control: some View {
        switch row.control {
        case .switch(let on):
            Toggle(isOn: Binding(get: { on }, set: { change(.on(on: $0)) })) { label }
        case .choice(let value, let options):
            Picker(selection: Binding(get: { value }, set: { change(.text(text: $0)) })) {
                ForEach(options, id: \.value) { Text($0.label).tag($0.value) }
            } label: { label }
        case .slider(let value, let min, let max, let step, let text):
            VStack(alignment: .leading, spacing: 4) {
                LabeledContent { Text(text) } label: { label }
                Slider(value: Binding(get: { value }, set: { if $0 != value { change(.number(number: $0)) } }), in: min...max, step: step)
                    .accessibilityLabel(row.label)
                    .accessibilityValue(text)
            }
        case .stepper(let value, let min, let max):
            Stepper(value: Binding(get: { Int(value) }, set: { change(.number(number: Double($0))) }), in: Int(min)...Int(max)) { label }
        case .color(let value):
            ColorPicker(selection: Binding(get: { Color(hex: value) ?? .blue }, set: { change(.text(text: $0.hex)) }), supportsOpacity: false) { label }
        case .action(let destructive, let question):
            Button(role: destructive ? .destructive : nil) { if question == nil { change(.on(on: true)) } else { asks = true } } label: { Text(row.label) }
                .confirmationDialog(question?.title ?? "", isPresented: $asks, titleVisibility: .visible) {
                    Button(question?.button ?? "", role: destructive ? .destructive : nil) { change(.on(on: true)) }
                } message: {
                    Text(question?.message ?? "")
                }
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
        case .pages: if let tracker { PagesScreen(tracker: tracker) }
        case .genreColors: if let tracker { GenreColorsScreen(tracker: tracker) }
        case .categories: if let tracker, let library = app.library(of: tracker) { CategoriesScreen(library: library) }
        case .groups: if let tracker { GroupsScreen(tracker: tracker) }
        case .hiddenPages: HiddenPagesScreen()
        case .readerButtons: ReaderButtonsScreen()
        case .appIcon: AppIconScreen()
        case .unwanted: if let tracker { HiddenSeriesScreen(tracker: tracker) }
        }
    }
}
