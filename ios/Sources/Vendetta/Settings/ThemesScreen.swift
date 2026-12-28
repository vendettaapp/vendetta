import SwiftUI
import VendettaCore

/// Themes that the user made.
// parity: app.own-themes
struct ThemesScreen: View {
    let tracker: Tracker
    @State private var editing: ThemeDraft?
    @State private var isDark = UITraitCollection.current.userInterfaceStyle == .dark
    @State private var deleting: ThemeVariant?
    @State private var error: CoreError?
    @State private var cachedThemes = Memoized<Int, [ThemeVariant]>()
    @Environment(AppModel.self) private var app
    @Environment(AppSettings.self) private var settings

    struct ThemeDraft: Identifiable {
        let id = UUID()
        var theme: ThemeVariant
    }

    var body: some View {
        let own = cachedThemes.value(for: settings.revision) { app.core.logErrors { try $0.customThemes() } ?? [] }
        return ThemedList {
            if !own.isEmpty {
                SwiftUI.Section {
                    ForEach(own, id: \.id) { theme in
                        Button { editing = ThemeDraft(theme: theme) } label: {
                            HStack(spacing: 14) {
                                IllustrationView(picture: themeIllustration(theme: theme), height: 64)
                                Text(theme.name)
                                Spacer()
                                if usesTheme(tracker: tracker, theme: theme.id) { Text(T.theme.inUse).font(.subheadline).foregroundStyle(.secondary) }
                            }
                            .contentShape(.rect)
                        }
                        .foregroundStyle(.primary)
                        // Without the role: with it, the row leaves at once and comes back while the question is open.
                        .swipeActions { Button(T.common.delete) { deleting = theme }.tint(.red) }
                        .contextMenu {
                            ShareLink(item: exportTheme(theme: theme))
                            RemoveButton(T.common.delete) { deleting = theme }
                        }
                    }
                }
            }
            SwiftUI.Section {
                Picker(T.theme.templates, selection: $isDark) {
                    Text(T.everything.light).tag(false)
                    Text(T.everything.dark).tag(true)
                }
                .pickerStyle(.segmented).labelsHidden()
                .listRowSeparator(.hidden)
                templates
            } header: { Text(T.theme.templates) }
            SwiftUI.Section {
                Button(T.theme.pasteATheme) {
                    do { editing = ThemeDraft(theme: try parseTheme(text: UIPasteboard.general.string ?? "")) } catch { self.error = error.core }
                }
            } footer: { Text(T.theme.theyCanBeChosenFor) }
        }
        .animation(.default, value: own.map(\.id))
        .navigationTitle(T.theme.yourThemes)
        .navigationBarTitleDisplayMode(.inline)
        .sheet(item: $editing) { ThemeEditor(tracker: tracker, theme: $0.theme) }
        .confirmation($deleting, { T.theme.deleteTheme(name: $0.name) }, message: T.theme.trackersGoBack, button: T.common.delete, action: delete)
        .alert(for: $error)
    }

    /// What the tracker looks like, and well-known color schemes.
    private var templates: some View {
        LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 12, alignment: .top), count: 3), spacing: 18) {
            ForEach(tracker.theme.variants.filter { $0.dark == isDark && !$0.id.hasPrefix("own:") } + themeTemplates(dark: isDark), id: \.name) { theme in
                Button { editing = ThemeDraft(theme: theme.id.isEmpty ? theme : copy(theme)) } label: {
                    VStack(spacing: 8) {
                        IllustrationView(picture: themeIllustration(theme: theme), height: 130)
                        Text(theme.name).font(.caption).multilineTextAlignment(.center).lineLimit(2)
                    }
                    .frame(maxWidth: .infinity)
                    .contentShape(.rect)
                }
                .buttonStyle(.plain)
            }
        }
        .padding(.vertical, 6)
    }

    private func copy(_ variant: ThemeVariant) -> ThemeVariant {
        var copy = variant
        (copy.id, copy.name) = ("", T.theme.myTheme)
        return copy
    }
    private func delete(_ theme: ThemeVariant) {
        do {
            try app.core.removeTheme(id: theme.id)
            try app.applySettingChange(.trackers)
        } catch { self.error = error.core }
        settings.reload()
    }
}
