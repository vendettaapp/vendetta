import SwiftUI
import VendettaCore

/// Which icon the app has on the home screen.
// parity: settings.app-icon
struct AppIconScreen: View {
    @State private var chosen = AppIcon.allCases.first { $0.file == UIApplication.shared.alternateIconName } ?? .v
    @State private var isRefused = false
    @Environment(\.palette) private var palette

    var body: some View {
        ThemedList {
            ForEach(AppIcon.allCases, id: \.self) { icon in
                Button { choose(icon) } label: {
                    HStack(spacing: 16) {
                        Image(uiImage: UIImage(named: icon.file ?? "icon") ?? UIImage()).resizable()
                            .frame(width: 60, height: 60).clipShape(.rect(cornerRadius: 13.5, style: .continuous))
                        Text(icon.label())
                        Spacer()
                        if icon == chosen { Image(systemName: "checkmark").fontWeight(.semibold).foregroundStyle(palette.link) }
                    }
                    .contentShape(.rect)
                }
                .buttonStyle(.plain)
                .accessibilityAddTraits(icon == chosen ? .isSelected : [])
            }
        }
        .navigationTitle(T.settings.appIcon)
        .navigationBarTitleDisplayMode(.inline)
        .alert(T.settings.iconNotChanged, isPresented: $isRefused) {}
    }

    private func choose(_ icon: AppIcon) {
        guard icon != chosen else { return }
        Task {
            do {
                try await UIApplication.shared.setAlternateIconName(icon.file)
                chosen = icon
            } catch { isRefused = true }
        }
    }
}

private extension AppIcon {
    /// Its name in Info.plist. The usual one has none.
    var file: String? {
        switch self {
        case .v: nil
        case .fu: "icon-fu60x60"
        case .fuku: "icon-fuku60x60"
        }
    }
}
