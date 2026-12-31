import SwiftUI
import VendettaCore

/// Turns inpainting on and off. Turning it on downloads the model.
// parity: reader.repaint
struct InpaintingScreen: View {
    private let inpainting = Inpainting.shared

    var body: some View {
        ThemedList {
            SwiftUI.Section {
                Toggle(T.settings.repaintDrawings, isOn: Binding(get: { inpainting.state != .off }, set: { inpainting.setEnabled($0) }))
                if case .loading(let progress) = inpainting.state { ProgressView(value: progress) }
            } footer: {
                VStack(alignment: .leading, spacing: 8) {
                    Text(T.reader.logosOverDrawingsGo)
                    Text(T.reader.itLoadsAFile(size: Int64(inpaintingModel().size).formatted(.byteCount(style: .file).locale(Texts.locale))))
                }
            }
        }
        .navigationTitle(T.settings.repaintDrawings)
        .navigationBarTitleDisplayMode(.inline)
    }
}
