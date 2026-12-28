import SwiftUI
import VendettaCore

/// The list of hidden pages, where the user can show them again.
// parity: reader.hide-page
struct HiddenPagesScreen: View {
    @State private var hiddenPages: [Row]?
    @Environment(AppSettings.self) private var settings
    @Environment(AppModel.self) private var app

    private struct Row {
        let hash: ImageHash
        let image: UIImage?
    }

    var body: some View {
        let hiddenPages = hiddenPages ?? []
        ThemedList {
            SwiftUI.Section {
                ForEach(hiddenPages, id: \.hash) { page in
                    HStack(spacing: Sizes.gap) {
                        if let image = page.image {
                            Image(uiImage: image).resizable().scaledToFit().frame(maxWidth: 160, maxHeight: 160).clipShape(.rect(cornerRadius: 6)).accessibilityLabel(T.reader.hiddenPage)
                        }
                        Spacer(minLength: 0)
                        Button(T.reader.showAgain) {
                            guard app.core.showErrors({ try $0.unhidePage(hash: page.hash) }) != nil else { return }
                            withAnimation { self.hiddenPages?.removeAll { $0.hash == page.hash } }
                            // The settings show the number of hidden pages.
                            settings.reload()
                        }
                        .buttonStyle(.bordered).buttonBorderShape(.capsule).controlSize(.small)
                    }
                }
            } footer: {
                if !hiddenPages.isEmpty { Text(T.reader.pagesThatLookLikeOne) }
            }
        }
        .overlay { if self.hiddenPages?.isEmpty == true { ContentUnavailableView(T.reader.noHiddenPages, systemImage: "eye.slash") } }
        .navigationTitle(T.reader.hiddenPages)
        .navigationBarTitleDisplayMode(.inline)
        .task { self.hiddenPages = ((try? await app.core.runInBackground { try $0.hiddenPages() }) ?? []).map { Row(hash: $0.hash, image: UIImage(data: $0.thumbnail)) } }
    }
}
