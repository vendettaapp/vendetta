import SwiftUI

/// A button that stands by itself below something.
struct PillButton: View {
    let title: String
    var systemImage: String?
    let action: () -> Void
    @Environment(\.palette) private var palette

    var body: some View {
        Button(action: action) {
            HStack(spacing: 6) {
                if let systemImage { Image(systemName: systemImage) }
                Text(title)
            }
            .font(.subheadline.weight(.semibold)).padding(.horizontal, 18).frame(minHeight: 40).pill(prominent: false, palette: palette)
            .expandHitArea(40)
        }
        .buttonStyle(.plain).foregroundStyle(palette.text)
    }
}
