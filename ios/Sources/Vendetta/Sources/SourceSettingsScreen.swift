import SwiftUI
import VendettaCore

/// A source's own settings, as its extension describes them.
// parity: sources.settings
struct SourceSettingsScreen: View {
    let source: ReadingSource
    @Environment(AppModel.self) private var app
    @State private var settings: [SourceSetting]?
    @State private var failure: CoreError?
    @State private var error: CoreError?
    @State private var editing: SourceSetting?
    @State private var text = ""

    var body: some View {
        ThemedList {
            if let settings {
                ForEach(settings, id: \.position) { setting in
                    row(setting).disabled(!setting.isEnabled)
                }
            } else if let failure {
                ErrorView(error: failure, compact: true) { await load() }
            } else {
                ProgressView().frame(maxWidth: .infinity)
            }
        }
        .navigationTitle(source.name)
        .navigationBarTitleDisplayMode(.inline)
        .task { await load() }
        .alert(editing?.title ?? "", isPresented: Binding(get: { editing != nil }, set: { if !$0 { editing = nil } }), presenting: editing) { setting in
            TextField("", text: $text).textInputAutocapitalization(.never).autocorrectionDisabled()
            Button(T.common.save) { change(setting, .text(value: text)) }
            Button(T.common.cancel, role: .cancel) {}
        } message: { setting in
            if case .text(_, let hint?) = setting.kind { Text(hint) }
        }
        .alert(for: $error)
    }

    @ViewBuilder
    private func row(_ setting: SourceSetting) -> some View {
        switch setting.kind {
        case .toggle(let on):
            Toggle(isOn: Binding(get: { on }, set: { change(setting, .toggle(isOn: $0)) })) { label(setting) }
        case .text(let value, _):
            Button {
                text = value
                editing = setting
            } label: { LabeledContent { Text(value).lineLimit(1) } label: { label(setting) } }
                .foregroundStyle(.primary)
        case .choice(let value, let options):
            Picker(selection: Binding(get: { value ?? "" }, set: { change(setting, .text(value: $0)) })) {
                ForEach(options, id: \.value) { Text($0.title).tag($0.value) }
            } label: { label(setting) }
                .pickerStyle(.navigationLink)
        case .multiChoice(let values, let options):
            NavigationLink {
                MultiChoiceScreen(title: setting.title, options: options, chosen: values) { change(setting, .multiChoice(values: $0)) }
            } label: {
                LabeledContent { Text(values.isEmpty ? T.sources.none : "\(values.count)") } label: { label(setting) }
            }
        }
    }

    private func label(_ setting: SourceSetting) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(setting.title)
            if let summary = setting.summary { Text(summary).font(.caption).foregroundStyle(.secondary) }
        }
    }

    private func load() async {
        failure = nil
        do { settings = try await app.core.sourceSettings(place: source.backend, source: source.id) } catch {
            if !error.isCancellation { failure = error.core }
        }
    }
    private func change(_ setting: SourceSetting, _ value: SourceSettingValue) {
        Task {
            do {
                settings = try await app.core.changeSourceSetting(place: source.backend, source: source.id, position: setting.position, value: value)
            } catch {
                self.error = error.core
                await load()
            }
        }
    }
}

private struct MultiChoiceScreen: View {
    let title: String
    let options: [SourceSettingOption]
    @State var chosen: [String]
    let change: ([String]) -> Void

    var body: some View {
        ThemedList(options, id: \.value) { option in
            Toggle(option.title, isOn: Binding(
                get: { chosen.contains(option.value) },
                set: { on in
                    chosen = options.map(\.value).filter { $0 == option.value ? on : chosen.contains($0) }
                    change(chosen)
                }
            ))
        }
        .navigationTitle(title)
        .navigationBarTitleDisplayMode(.inline)
    }
}
