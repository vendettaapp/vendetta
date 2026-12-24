import SwiftUI
import VendettaCore

/// Pages that were hidden, to bring them back.
// parity: reader.hide-page
struct HiddenPagesScreen: View {
    @State private var hidden: [Row]?
    @Environment(AppSettings.self) private var settings
    @Environment(AppModel.self) private var app

    private struct Row {
        let look: PageLook
        let image: UIImage?
    }

    var body: some View {
        let hidden = hidden ?? []
        ThemedList {
            SwiftUI.Section {
                ForEach(hidden, id: \.look) { page in
                    HStack(spacing: Sizes.gap) {
                        if let image = page.image {
                            Image(uiImage: image).resizable().scaledToFit().frame(maxWidth: 160, maxHeight: 160).clipShape(.rect(cornerRadius: 6)).accessibilityLabel(T.reader.hiddenPage)
                        }
                        Spacer(minLength: 0)
                        Button(T.reader.showAgain) {
                            guard app.core.attempt({ try $0.showPageAgain(look: page.look) }) != nil else { return }
                            withAnimation { self.hidden?.removeAll { $0.look == page.look } }
                            // They are counted there.
                            settings.reload()
                        }
                        .buttonStyle(.bordered).buttonBorderShape(.capsule).controlSize(.small)
                    }
                }
            } footer: {
                if !hidden.isEmpty { Text(T.reader.pagesThatLookLikeOne) }
            }
        }
        .overlay { if self.hidden?.isEmpty == true { ContentUnavailableView(T.reader.noHiddenPages, systemImage: "eye.slash") } }
        .navigationTitle(T.reader.hiddenPages)
        .navigationBarTitleDisplayMode(.inline)
        .task { self.hidden = ((try? await app.core.away { try $0.hiddenPages() }) ?? []).map { Row(look: $0.look, image: UIImage(data: $0.picture)) } }
    }
}
