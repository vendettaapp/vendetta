import SwiftUI
import VendettaCore

/// Gives a series another name than the tracker does.
// parity: series.own-title
struct CustomTitleAlert: ViewModifier {
    @Binding var isPresented: Bool
    let info: SeriesInfo?
    @Binding var own: String
    @State private var text = ""

    func body(content: Content) -> some View {
        // With an own title, the tracker's is the first of the others.
        let original = own.isEmpty ? nil : info?.altTitles.first
        content
            .alert(T.series.ownTitle.trimmingCharacters(in: ["…"]), isPresented: $isPresented) {
                TextField(info?.title ?? "", text: $text)
                Button(T.common.save) { own = text.trimmingCharacters(in: .whitespacesAndNewlines) }
                if let original { Button(T.series.useTitle(title: original)) { own = "" } }
                Button(T.common.cancel, role: .cancel) {}
            } message: { Text(T.series.ownTitleText) }
            .onChange(of: isPresented) { if isPresented { text = info?.title ?? "" } }
    }
}
