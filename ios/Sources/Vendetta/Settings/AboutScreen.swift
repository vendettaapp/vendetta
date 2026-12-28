import SwiftUI
import VendettaCore

// parity: settings.about, trackers.updates, app.updates, app.discord
struct AboutScreen: View {
    @Environment(AppModel.self) private var app
    @Environment(AppSettings.self) private var settings
    @State private var isResetting = false
    @State private var isUpdating = false
    @State private var isCheckingForUpdate = false
    @State private var isUpToDate = false
    @State private var isReporting = false
    @State private var availableUpdate: AppRelease?
    @State private var error: CoreError?

    var body: some View {
        @Bindable var settings = settings
        ThemedForm {
            SwiftUI.Section {
                LabeledContent(String("Vendetta"), value: app.core.appVersion())
                if let end = SigningExpiry.expiresAt { LabeledContent(T.releases.worksUntil, value: end.text(date: .abbreviated, time: .shortened)) }
                if app.core.canCheckForUpdates() {
                    Button {
                        isCheckingForUpdate = true
                        Task {
                            do {
                                availableUpdate = try await app.core.checkForUpdate()
                                isUpToDate = availableUpdate == nil
                            } catch { self.error = error.core }
                            isCheckingForUpdate = false
                        }
                    } label: {
                        HStack {
                            Text(isCheckingForUpdate ? T.settings.looking : T.releases.check)
                            if isCheckingForUpdate { Spacer(); ProgressView() }
                        }
                    }
                    .disabled(isCheckingForUpdate)
                    Toggle(T.releases.checkAtStart, isOn: $settings.options.checksForUpdates)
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
                Button(T.settings.reportAProblem) { isReporting = true }
                NavigationLink(T.settings.licenses) { LicensesScreen() }
            } footer: {
                Text(T.settings.reportNeedsAccount)
            }
            SwiftUI.Section {
                Button(T.settings.resetAllSettings, role: .destructive) { isResetting = true }
                    .confirmationDialog(T.settings.resetAllSettings2, isPresented: $isResetting, titleVisibility: .visible) {
                        Button(T.common.reset, role: .destructive) {
                            // The app may be locked while the phone isn't.
                            Task {
                                if settings.usesAppLock, await !AppLock.shared.authenticate(T.settings.resetTheSettings) { return }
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
        .sheet(item: $availableUpdate) { ReleaseSheet(release: $0) }
        // parity: app.report
        .alert(T.settings.reportAProblem, isPresented: $isReporting) {
            Button(T.log.copyAndContinue) {
                Task {
                    UIPasteboard.general.string = await Logbook.shortText()
                    Browser.openReport(hasLog: true)
                }
            }
            Button(T.log.continueWithout) { Browser.openReport(hasLog: false) }
            Button(T.common.cancel, role: .cancel) {}
        } message: { Text(T.log.reportText) }
        .alert(T.releases.upToDate, isPresented: $isUpToDate) {}
        .alert(for: $error)
    }
}

/// The work of others that is in the app.
// parity: settings.licences
private struct LicensesScreen: View {
    private let all = licenses()
    @Environment(\.palette) private var palette

    var body: some View {
        ThemedList {
            SwiftUI.Section {
                ForEach(Array(all.enumerated()), id: \.offset) { _, entry in
                    NavigationLink {
                        ScrollView {
                            VStack(alignment: .leading, spacing: 16) {
                                if entry.names.count > 1 { Text(entry.names.joined(separator: ", ")).font(.footnote).foregroundStyle(.secondary) }
                                Text(entry.text).font(.caption.monospaced()).textSelection(.enabled)
                            }
                            .frame(maxWidth: .infinity, alignment: .leading).padding(20)
                        }
                        .themedBackground(palette)
                        .navigationTitle(entry.license)
                        .navigationBarTitleDisplayMode(.inline)
                    } label: {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(entry.names.joined(separator: ", ")).lineLimit(2)
                            Text(entry.license).font(.footnote).foregroundStyle(.secondary)
                        }
                    }
                }
            } footer: {
                Text(T.settings.vendettaIsBuiltWithThese)
            }
        }
        .navigationTitle(T.settings.licenses)
        .navigationBarTitleDisplayMode(.inline)
    }
}
