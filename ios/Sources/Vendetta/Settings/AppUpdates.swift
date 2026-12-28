import SwiftUI
import UserNotifications
import VendettaCore
import WidgetShare

extension AppRelease: Identifiable {
    public var id: String { version }
}

/// What a newer version of the app brings, and the way to it.
// parity: app.updates
struct ReleaseSheet: View {
    let release: AppRelease
    @State private var isUpdating = false
    @Environment(AppModel.self) private var app
    @Environment(\.palette) private var palette
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 8) {
                Text(T.releases.isAvailable(version: release.version)).font(.title2.bold()).padding(.bottom, 4).accessibilityAddTraits(.isHeader)
                ForEach(Array(release.notes.enumerated()), id: \.offset) { _, note in line(note) }
            }
            .foregroundStyle(palette.text).tint(palette.link)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, 20).padding(.top, 28).padding(.bottom, 20)
        }
        .safeAreaInset(edge: .bottom, spacing: 0) {
            HStack(spacing: Sizes.gap) {
                button(T.releases.dismiss, isMain: false) { dismiss() }
                button(T.releases.update, isMain: true) {
                    isUpdating = true
                    let (core, url) = (app.core, URL(string: release.url))
                    Task {
                        // Also when that fails, it is the user's to update.
                        // parity: backup.before_update
                        do { _ = try await core.runInBackground { try $0.createLocalBackupBeforeUpdate() } } catch { Logbook.add(.problem, .backups, "No backup before the update: \(error.logText)") }
                        if let url { Browser.openExternally(for: url) }
                    }
                    dismiss()
                }
            }
            .buttonStyle(.plain)
            .padding(.horizontal, Sizes.margin).padding(.vertical, 12)
            .background(palette.background)
        }
        .opaqueSheet()
        // Also when it was swiped away.
        .onDisappear { if !isUpdating { app.core.showErrors { try $0.skipRelease(version: release.version) } } }
    }

    @ViewBuilder private func line(_ note: ReleaseNote) -> some View {
        switch note {
        case .heading(let text): Text(Spoilers.styled(text)).font(.headline).padding(.top, 10).accessibilityAddTraits(.isHeader)
        case .item(let text):
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Text(verbatim: "•").foregroundStyle(palette.muted).accessibilityHidden(true)
                Text(Spoilers.styled(text))
            }
            .font(.subheadline)
        case .text(let text): Text(Spoilers.styled(text)).font(.subheadline)
        }
    }

    private func button(_ title: String, isMain: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(title).font(.subheadline.weight(.semibold)).lineLimit(1).minimumScaleFactor(0.75)
                .foregroundStyle(isMain ? palette.onPrimary : palette.text)
                .padding(.horizontal, 12).frame(maxWidth: .infinity, minHeight: 48)
                .background(isMain ? palette.primary : palette.fill, in: palette.control)
                .contentShape(palette.control)
        }
    }
}

extension AppModel {
    /// Once the app is there: a word about the Discord the first time, and later about a newer version.
    func showStartupPrompts() async {
        if core.logErrors({ try $0.isFirstStart() }) == true { return showsDiscordPrompt = true }
        guard let found = try? await core.checkForUpdateAtStart(), sheet == nil, activeReader == nil, !showsSettings else { return }
        availableUpdate = found
    }
}

extension View {
    // parity: app.discord
    func startupPrompts(_ app: AppModel) -> some View {
        @Bindable var app = app
        return sheet(item: $app.availableUpdate) { ReleaseSheet(release: $0) }
            .alert(T.community.joinQuestion, isPresented: $app.showsDiscordPrompt) {
                Button(T.community.notNow, role: .cancel) { app.core.showErrors { try $0.completeFirstStart() } }
                Button(T.community.join) {
                    app.core.showErrors { try $0.completeFirstStart() }
                    Browser.openDiscord()
                }
            } message: {
                Text(T.community.joinText)
            }
    }
}

/// How long this copy of the app opens. One that was installed from a file has an end, often after a week.
// parity: app.signature
enum SigningExpiry {
    /// Nothing for copies from a store.
    static var expiresAt: Date? { Profile.current.expiresAt }

    /// The day before, if notifications are allowed. Renewing it moves this one, too.
    static func scheduleWarning() {
        guard let expiresAt, let day = Calendar.current.date(byAdding: .day, value: -1, to: expiresAt), day > .now else { return }
        let content = UNMutableNotificationContent()
        content.title = T.releases.stopsWorkingTomorrow
        content.body = T.releases.installItAgain
        content.sound = .default
        let trigger = UNTimeIntervalNotificationTrigger(timeInterval: day.timeIntervalSinceNow, repeats: false)
        UNUserNotificationCenter.current().add(UNNotificationRequest(identifier: "signature", content: content, trigger: trigger))
    }
}
