import SwiftUI
import VendettaCore

struct ErrorView: View {
    let error: CoreError
    var compact = false
    let retry: () async -> Void
    @State private var busy = false
    @Environment(\.palette) private var palette

    var body: some View {
        VStack(spacing: 8) {
            if !compact { Image(systemName: "wifi.exclamationmark").font(.largeTitle).foregroundStyle(palette.muted) }
            Text(error.title).font(.headline).foregroundStyle(palette.text)
            Text(error.detail).font(.subheadline).foregroundStyle(palette.muted).multilineTextAlignment(.center)
            Button {
                Task {
                    busy = true
                    SiteCheck.shared.allow(error.check)
                    await retry()
                    busy = false
                }
            } label: {
                Text(busy ? T.page.trying : error.check == nil ? T.page.tryAgain : T.common.openCheck)
                    .font(.subheadline.weight(.semibold))
                    .foregroundStyle(palette.text)
                    .padding(.horizontal, 18)
                    .frame(minHeight: 40)
                    .pill(prominent: false, palette: palette)
            }
            .buttonStyle(.plain)
            .disabled(busy)
            .padding(.top, 4)
        }
        .padding(24)
        .frame(maxWidth: .infinity)
    }
}
