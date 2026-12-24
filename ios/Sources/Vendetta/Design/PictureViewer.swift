import SwiftUI
import VendettaCore

struct Viewed: Identifiable { let id: String }

/// What someone posted, large.
// parity: page.comment-pictures
struct PictureViewer: View {
    let images: [String]
    @State var selected: String
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            TabView(selection: $selected) {
                ForEach(images, id: \.self) { ZoomableImage(cover: SeriesCover(image: $0, thumbnail: nil, label: T.comments.picture)).tag($0).ignoresSafeArea(edges: .horizontal) }
            }
            .tabViewStyle(.page(indexDisplayMode: images.count > 1 ? .always : .never))
            .background(.black)
            .toolbarBackground(.hidden, for: .navigationBar)
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button(T.common.close, systemImage: "xmark") { dismiss() } } }
        }
        .preferredColorScheme(.dark)
        .tint(.white)
    }
}
