import SwiftUI
import VendettaCore

struct ThemeEditor: View {
    let tracker: Tracker
    @State var theme: ThemeVariant
    @State private var error: CoreError?
    @Environment(AppModel.self) private var app
    @Environment(AppSettings.self) private var settings
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            ThemedForm {
                SwiftUI.Section {
                    IllustrationView(picture: themeIllustration(theme: theme), height: 220).frame(maxWidth: .infinity)
                }
                .listRowBackground(Color.clear)
                SwiftUI.Section {
                    LabeledContent(T.theme.name) { TextField(T.theme.myTheme, text: $theme.name).multilineTextAlignment(.trailing) }
                    Toggle(T.theme.dark, isOn: $theme.dark)
                } footer: { Text(T.theme.saysWhetherBarsMenusAnd).muted() }
                SwiftUI.Section {
                    ForEach(themeParts(), id: \.id) { part in
                        ColorPicker(part.label, selection: Binding(get: { Color(hex: themeColor(theme: theme, part: part.id)) ?? .clear }, set: { theme.colors[part.id] = $0.hex }), supportsOpacity: false)
                    }
                } header: { Text(T.theme.colors).muted() } footer: {
                    if let warning = themeContrastWarning(theme: theme) { Label(warning, systemImage: "exclamationmark.triangle") }
                }
                SwiftUI.Section { ShareLink(T.theme.shareTheme, item: exportTheme(theme: theme)) }
            }
            .navigationTitle(theme.id.isEmpty ? T.theme.newTheme : T.theme.editTheme)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button(T.common.cancel) { dismiss() } }
                ToolbarItem(placement: .confirmationAction) { Button(T.common.save, action: save) }
            }
            .alert(for: $error)
        }
    }

    private func save() {
        do {
            let isNew = theme.id.isEmpty
            let id = try app.core.saveTheme(theme: theme)
            if isNew { _ = try app.core.changeSetting(id: "theme", value: .text(text: id), tracker: tracker.id) }
            try app.applySettingChange(.trackers)
            settings.reload()
            dismiss()
        } catch { self.error = error.core }
    }
}
