import SwiftUI
import VendettaCore

/// Pages to see again, by series. They stay here, also when their source is gone.
// parity: reader.favorite-pages
struct FavoritePagesList: View {
    let tracker: Tracker
    @State private var query = ""
    @State private var loadedPages: [FavoriteSeries]?
    @State private var viewedPage: ImageViewerItem?
    /// Set while several are being picked.
    @State private var selected: Set<String>?
    @State private var sharedImages: SharedImages?
    @State private var error: CoreError?
    @Environment(\.palette) private var palette
    @Environment(\.perform) private var perform
    @Environment(AppModel.self) private var app

    private struct LoadKey: Equatable {
        let readings: Int
        let query: String
    }

    var body: some View {
        let loadedPages = loadedPages ?? []
        let all = loadedPages.flatMap(\.pages)
        ScrollView {
            if !all.isEmpty || !query.isEmpty { SearchField(hint: T.search.search, text: $query).padding(.top, 4) }
            LazyVStack(alignment: .leading, spacing: 20) {
                ForEach(loadedPages, id: \.item.id) { series in
                    VStack(alignment: .leading, spacing: 10) {
                        Button { perform.series(series.item, from: "pages") } label: {
                            HStack(spacing: 4) {
                                Text(series.item.title).font(.subheadline.weight(.semibold)).foregroundStyle(palette.text).lineLimit(1)
                                Image(systemName: "chevron.right").font(.caption.weight(.semibold)).foregroundStyle(palette.muted)
                            }
                        }
                        .buttonStyle(.plain)
                        LazyVGrid(columns: [GridItem(.adaptive(minimum: 100), spacing: 10)], spacing: 14) {
                            ForEach(series.pages, id: \.id) { page in cell(page) }
                        }
                    }
                }
            }
            .padding(.horizontal, Sizes.margin).padding(.vertical, 12)
        }
        .overlay {
            if self.loadedPages?.isEmpty == true {
                if query.isEmpty {
                    ContentUnavailableView(T.reader.noFavoritePages, systemImage: "heart", description: Text(T.reader.holdAPageToAddIt))
                } else { ContentUnavailableView.search(text: query) }
            }
        }
        .safeAreaInset(edge: .bottom) {
            if let selected {
                let picked = all.filter { selected.contains($0.id) }
                HStack(spacing: 0) {
                    Button { share(picked) } label: { SelectionLabel(T.readerButton.share, "square.and.arrow.up") }.disabled(picked.isEmpty)
                    Button { remove(picked) } label: { SelectionLabel(T.common.remove, "trash") }.disabled(picked.isEmpty)
                    Button { withAnimation(.snappy) { self.selected = nil } } label: { SelectionLabel(T.common.done, "checkmark") }
                }
                .selectionBar(palette)
            }
        }
        .toolbar {
            if !all.isEmpty { ToolbarItem(placement: .topBarTrailing) {
                Menu { Button(T.library.select, systemImage: "checkmark.circle") { withAnimation(.snappy) { selected = [] } } } label: { Label(T.common.options, systemImage: "ellipsis") }
            } }
        }
        .fullScreenCover(item: $viewedPage) { FavoritePageViewer(pages: all, selected: $0.id, share: share, remove: remove, open: open) }
        .sheet(item: $sharedImages) { ShareSheet(files: $0.files).presentationDetents([.medium, .large]) }
        .alert(for: $error)
        .task(id: LoadKey(readings: app.historyRevision, query: query)) {
            let new = try? await app.core.runInBackground { [tracker, query] core in core.logErrors { try $0.favoritePages(tracker: tracker.id, series: nil, query: query) } ?? [] }
            if !Task.isCancelled { self.loadedPages = new ?? [] }
        }
    }

    private func cell(_ page: FavoritePage) -> some View {
        Button {
            guard let selected else { return viewedPage = ImageViewerItem(id: page.id) }
            self.selected = selected.symmetricDifference([page.id])
        } label: {
            VStack(spacing: 4) {
                Color.clear.aspectRatio(0.7, contentMode: .fit)
                    .overlay { RemoteImage(page.imageUrl, size: 200, icon: "photo", isMature: page.item.mature) }
                    .clipShape(.rect(cornerRadius: 6))
                    .modifier(SelectionMark(isOn: selected?.contains(page.id)))
                Text(page.chapterName).font(.caption).foregroundStyle(palette.muted).lineLimit(1)
            }
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(page.label)
        .contextMenu {
            Button(T.reader.openChapter, systemImage: "book") { open(page) }
            Button(T.readerButton.share, systemImage: "square.and.arrow.up") { share([page]) }
            Divider()
            RemoveButton(T.common.remove) { remove([page]) }
        }
    }

    private func open(_ page: FavoritePage) {
        viewedPage = nil
        Task { await app.open(page) }
    }
    private func remove(_ pages: [FavoritePage]) {
        app.offerUndo(app.core.showErrors { try $0.removeFavoritePages(ids: pages.map(\.id)) })
        (viewedPage, selected) = (nil, nil)
        app.historyChanged()
    }
    private func share(_ pages: [FavoritePage]) {
        Task {
            do {
                var files: [URL] = []
                for page in pages {
                    guard let url = page.imageUrl.flatMap(URL.init(string:)) else { continue }
                    files.append(try await SharedImage.writeFile(try await ImageLoader.shared.data(url), name: "\(page.item.title) \(page.label)").file)
                }
                // One cover can't go on top of another.
                viewedPage = nil
                if !files.isEmpty { sharedImages = SharedImages(files: files) }
            } catch { self.error = error.core }
        }
    }
}

extension FavoritePage {
    var label: String { T.history.atPage(chapter: chapterName, page: page + 1) }
}

/// One of them large, with the others to its sides.
private struct FavoritePageViewer: View {
    let pages: [FavoritePage]
    @State var selected: String
    let share: ([FavoritePage]) -> Void
    let remove: ([FavoritePage]) -> Void
    let open: (FavoritePage) -> Void
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        let shown = pages.first { $0.id == selected }
        NavigationStack {
            TabView(selection: $selected) {
                ForEach(pages, id: \.id) { ZoomableImage(cover: SeriesCover(image: $0.imageUrl ?? "", thumbnail: nil, label: $0.label)).tag($0.id).ignoresSafeArea(edges: .horizontal) }
            }
            .tabViewStyle(.page(indexDisplayMode: .never))
            .safeAreaInset(edge: .bottom, spacing: 12) {
                if let shown {
                    Button { open(shown) } label: {
                        Text(T.reader.openChapter).font(.subheadline.weight(.semibold)).frame(maxWidth: .infinity, minHeight: 44).pill(prominent: false, palette: Palette()).contentShape(.capsule)
                    }
                    .buttonStyle(.plain).padding(.horizontal, Sizes.margin).padding(.bottom, 8)
                }
            }
            .background(.black)
            .navigationTitle(shown?.label ?? "")
            .navigationBarTitleDisplayMode(.inline)
            .toolbarBackground(.hidden, for: .navigationBar)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button(T.common.close, systemImage: "xmark") { dismiss() } }
                if let shown {
                    ToolbarItem(placement: .primaryAction) { Button(T.readerButton.share, systemImage: "square.and.arrow.up") { share([shown]) } }
                    ToolbarItem(placement: .primaryAction) { Button(T.common.remove, systemImage: "trash") { remove([shown]) } }
                }
            }
        }
        .preferredColorScheme(.dark)
        .tint(.white)
    }
}
