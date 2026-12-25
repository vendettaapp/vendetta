import SwiftUI
import VendettaCore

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
                    if let url = URL(string: release.url) { Browser.leave(for: url) }
                    dismiss()
                }
            }
            .buttonStyle(.plain)
            .padding(.horizontal, Sizes.margin).padding(.vertical, 12)
            .background(palette.background)
        }
        .solidSheet()
        // Also when it was swiped away.
        .onDisappear { if !isUpdating { app.core.attempt { try $0.skipRelease(version: release.version) } } }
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
    func greet() async {
        if (try? core.isFirstStart()) == true { return offersDiscord = true }
        guard let found = try? await core.findReleaseAtStart(), sheet == nil, reading == nil, !showsSettings else { return }
        release = found
    }
}

extension View {
    // parity: app.discord
    func greetings(_ app: AppModel) -> some View {
        @Bindable var app = app
        return sheet(item: $app.release) { ReleaseSheet(release: $0) }
            .alert(T.community.joinQuestion, isPresented: $app.offersDiscord) {
                Button(T.community.notNow, role: .cancel) { app.core.attempt { try $0.endFirstStart() } }
                Button(T.community.join) {
                    app.core.attempt { try $0.endFirstStart() }
                    Browser.openDiscord()
                }
            } message: {
                Text(T.community.joinText)
            }
    }
}
