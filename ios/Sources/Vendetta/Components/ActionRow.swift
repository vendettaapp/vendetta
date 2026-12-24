import SwiftUI
import VendettaCore

struct ActionRow: View {
    let buttons: [ActionButton]
    @Environment(\.palette) private var palette
    @Environment(\.perform) private var perform

    var body: some View {
        HStack(spacing: 10) {
            ForEach(Array(buttons.enumerated()), id: \.offset) { _, button in
                Button { perform(button.action) } label: { label(button) }.buttonStyle(.plain)
            }
        }
        .padding(.horizontal, Sizes.margin)
    }

    private func label(_ button: ActionButton) -> some View {
        HStack(spacing: 6) {
            if let icon = symbol(button.icon) { Image(systemName: icon) }
            Text(button.title).lineLimit(1).minimumScaleFactor(0.8)
        }
        .font(.subheadline.weight(.semibold))
        .foregroundStyle(button.prominent ? palette.onPrimary : palette.text)
        .padding(.horizontal, 10)
        .frame(maxWidth: .infinity, minHeight: 44)
        .pill(prominent: button.prominent, palette: palette)
        .contentShape(palette.control)
    }
}
