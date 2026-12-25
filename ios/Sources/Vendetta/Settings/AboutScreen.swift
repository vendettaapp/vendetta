import SwiftUI
import VendettaCore

// parity: settings.about, trackers.updates, app.updates, app.discord
struct AboutScreen: View {
    @Environment(AppModel.self) private var app
    @Environment(AppSettings.self) private var settings
    @State private var isResetting = false
    @State private var isUpdating = false
    @State private var isLooking = false
    @State private var isNewest = false
    @State private var found: AppRelease?
    @State private var error: CoreError?

    var body: some View {
        @Bindable var settings = settings
        ThemedForm {
            SwiftUI.Section {
                LabeledContent(String("Vendetta"), value: app.core.appVersion())
                if app.core.findsReleases() {
                    Button {
                        isLooking = true
                        Task {
                            do {
                                found = try await app.core.findRelease()
                                isNewest = found == nil
                            } catch { self.error = error.core }
                            isLooking = false
                        }
                    } label: {
                        HStack {
                            Text(isLooking ? T.settings.looking : T.releases.check)
                            if isLooking { Spacer(); ProgressView() }
                        }
                    }
                    .disabled(isLooking)
                    Toggle(T.releases.checkAtStart, isOn: $settings.options.checksReleases)
                }
            }
            SwiftUI.Section {
                ForEach(app.trackers, id: \.id) { LabeledContent($0.name, value: $0.version) }
                Button {
                    isUpdating = true
                    Task {
                        do { try await app.updateTrackers(force: true) } catch { self.error = error.core }
                        isUpdating = false
                    }
                } label: {
                    HStack {
                        Text(isUpdating ? T.settings.looking : T.settings.updateTrackers)
                        if isUpdating { Spacer(); ProgressView() }
                    }
                }
                .disabled(isUpdating)
            }
            SwiftUI.Section {
                Button(T.community.joinTheDiscord) { Browser.openDiscord() }
                NavigationLink(T.settings.licences) { LicencesScreen() }
            }
            SwiftUI.Section {
                NavigationLink(T.settings.log) { LogScreen() }
            } footer: {
                Text(T.settings.whatTheAppDidSince)
            }
            SwiftUI.Section {
                Button(T.settings.resetAllSettings, role: .destructive) { isResetting = true }
                    .confirmationDialog(T.settings.resetAllSettings2, isPresented: $isResetting, titleVisibility: .visible) {
                        Button(T.common.reset, role: .destructive) {
                            // Whoever holds the phone may not be the one who locked it.
                            Task {
                                if settings.locks, await !AppLock.shared.ask(T.settings.resetTheSettings) { return }
                                do { try app.core.resetSettings() } catch { self.error = error.core }
                                settings.reload()
                            }
                        }
                    } message: {
                        Text(T.settings.yourLibraryCategoriesHistoryLinked)
                    }
            }
        }
        .navigationTitle(T.settings.about)
        .navigationBarTitleDisplayMode(.inline)
        .sheet(item: $found) { ReleaseSheet(release: $0) }
        .alert(T.releases.upToDate, isPresented: $isNewest) {}
        .alert(for: $error)
    }
}

/// The work of others that is in the app.
// parity: settings.licences
private struct LicencesScreen: View {
    private let all = licences()
    @Environment(\.palette) private var palette

    var body: some View {
        ThemedList {
            SwiftUI.Section {
                ForEach(Array(all.enumerated()), id: \.offset) { _, licence in
                    NavigationLink {
                        ScrollView {
                            VStack(alignment: .leading, spacing: 16) {
                                if licence.names.count > 1 { Text(licence.names.joined(separator: ", ")).font(.footnote).foregroundStyle(.secondary) }
                                Text(licence.text).font(.caption.monospaced()).textSelection(.enabled)
                            }
                            .frame(maxWidth: .infinity, alignment: .leading).padding(20)
                        }
                        .themedBackground(palette)
                        .navigationTitle(licence.licence)
                        .navigationBarTitleDisplayMode(.inline)
                    } label: {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(licence.names.joined(separator: ", ")).lineLimit(2)
                            Text(licence.licence).font(.footnote).foregroundStyle(.secondary)
                        }
                    }
                }
            } footer: {
                Text(T.settings.vendettaIsBuiltWithThese)
            }
        }
        .navigationTitle(T.settings.licences)
        .navigationBarTitleDisplayMode(.inline)
    }
}
