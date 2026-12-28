import SwiftUI
import VendettaCore

/// Shows thumbnails of all pages. Hidden pages are faint and can be shown again.
// parity: reader.slider, reader.hide-here, reader.share-pages
struct PageGrid: View {
    let model: ReaderModel
    /// The source indices of the selected pages. Nil if nothing is being selected.
    @State private var selectedPages: Set<Int>?
    /// Loads the pages before they are shared.
    @State private var loadTask: Task<Void, Never>?
    @State private var loadedCount = 0
    @State private var sharedPictures: SharedImages?
    @State private var error: CoreError?
    @Environment(\.dismiss) private var dismiss
    @Environment(\.palette) private var palette

    var body: some View {
        let chapter = model.current
        let shown = Set(chapter.pages)
        NavigationStack {
            ScrollViewReader { proxy in
                ScrollView {
                    LazyVGrid(columns: [GridItem(.adaptive(minimum: 100), spacing: 10)], spacing: 14) {
                        ForEach(chapter.allPages, id: \.sourceIndex) { page in cell(page, isShown: shown.contains(page)) }
                    }
                    .padding(16)
                }
                .task {
                    // Before that the sheet has no size, so the grid can't scroll to a row.
                    try? await Task.sleep(for: .seconds(0.05))
                    proxy.scrollTo(model.sourceIndex(in: chapter, model.page), anchor: .center)
                }
            }
            .safeAreaInset(edge: .bottom) { if let selectedPages { bar(chapter.allPages.filter { selectedPages.contains($0.sourceIndex) }, shown) } }
            .navigationTitle(T.reader.pages)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { if selectedPages == nil { Button(T.library.select) { withAnimation(.snappy) { selectedPages = [] } } } }
                ToolbarItem(placement: .confirmationAction) { Button(T.common.done) { if selectedPages == nil { dismiss() } else { endSelection() } } }
            }
        }
        .opaqueSheet()
        .sheet(item: $sharedPictures) { ShareSheet(files: $0.files).presentationDetents([.medium, .large]) }
        .alert(for: $error)
        .onDisappear { loadTask?.cancel() }
    }

    @ViewBuilder private func cell(_ page: ReaderPage, isShown: Bool) -> some View {
        let isCurrent = isShown && page.index == model.page
        let tile = VStack(spacing: 4) {
            Thumbnail(model: model, page: page, isCurrent: isCurrent)
                .opacity(isShown ? 1 : 0.35)
                .overlay { if !isShown { Image(systemName: "eye.slash").font(.title3) } }
                .modifier(SelectionMark(isOn: selectedPages?.contains(page.sourceIndex)))
            Text(isShown ? "\(page.index + 1)" : " ").font(.caption.monospacedDigit().weight(isCurrent ? .bold : .regular))
        }
        Group {
            if let selectedPages {
                Button { self.selectedPages = selectedPages.symmetricDifference([page.sourceIndex]) } label: { tile }
                    .disabled(loadTask != nil)
                    .accessibilityAddTraits(selectedPages.contains(page.sourceIndex) ? .isSelected : [])
            } else if isShown {
                Button {
                    dismiss()
                    model.scrub(to: page.index)
                } label: { tile }
                .contextMenu { Button(T.reader.hideOnlyHere, systemImage: "rectangle.slash") { model.skipPages([page]) } }
            } else {
                Menu { Button(T.reader.showAgain, systemImage: "eye") { model.restorePages([page]) } } label: { tile }
            }
        }
        .buttonStyle(.plain)
        .accessibilityLabel(isShown ? T.reader.page(number: page.index + 1) : T.reader.hiddenPage)
    }

    private func bar(_ pages: [ReaderPage], _ shown: Set<ReaderPage>) -> some View {
        HStack(spacing: 0) {
            if loadTask != nil {
                HStack(spacing: 10) {
                    ProgressView()
                    Text("\(loadedCount) / \(pages.count)").font(.subheadline.monospacedDigit()).environment(\.layoutDirection, .leftToRight)
                }
                .frame(maxWidth: .infinity, minHeight: 44)
                Button { cancelLoading() } label: { SelectionLabel(T.common.cancel, "xmark") }
            } else {
                Button { share(pages) } label: { SelectionLabel(T.readerButton.share, "square.and.arrow.up") }.disabled(pages.isEmpty)
                if !pages.isEmpty, shown.isDisjoint(with: pages) {
                    Button { model.restorePages(pages); endSelection() } label: { SelectionLabel(T.reader.showAgain, "eye") }
                } else {
                    Button { model.skipPages(pages.filter(shown.contains)); endSelection() } label: { SelectionLabel(T.reader.hideOnlyHere, "rectangle.slash") }.disabled(pages.isEmpty)
                }
            }
        }
        .selectionBar(palette)
    }

    private func endSelection() {
        cancelLoading()
        withAnimation(.snappy) { selectedPages = nil }
    }
    private func cancelLoading() {
        loadTask?.cancel()
        (loadTask, loadedCount) = (nil, 0)
    }
    private func share(_ pages: [ReaderPage]) {
        loadTask = Task {
            do {
                var files: [URL] = []
                for page in pages {
                    files.append(try await SharedImage.writeFile(try await model.loader.originalData(page), name: model.fileName(of: page)).file)
                    try Task.checkCancellation()
                    loadedCount += 1
                }
                sharedPictures = SharedImages(files: files)
            } catch { if !error.isCancellation { self.error = error.core } }
            if !Task.isCancelled { cancelLoading() }
        }
    }
}

/// The row of thumbnails above the slider. Scrolling it moves through the chapter.
// parity: reader.scrub
struct ThumbnailStrip: View {
    let model: ReaderModel
    @Binding var index: Int?
    private static let size: CGFloat = 60

    var body: some View {
        // The margin has to be right from the start, as the row would open at another page otherwise.
        GeometryReader { geometry in
            Sideways(margin: max((geometry.size.width - Self.size) / 2, 0)) {
                LazyHStack(alignment: .bottom, spacing: 12) {
                    ForEach(model.current.pages, id: \.index) { page in
                        let isCurrent = page.index == index
                        Button { withAnimation(.snappy) { index = page.index } } label: {
                            VStack(spacing: 6) {
                                Thumbnail(model: model, page: page, isCurrent: isCurrent)
                                    .scaleEffect(isCurrent ? 1.2 : 1, anchor: .bottom)
                                Text("\(page.index + 1)")
                                    .font(.caption2.monospacedDigit().weight(isCurrent ? .bold : .regular)).opacity(isCurrent ? 1 : 0.7).fixedSize()
                                    .environment(\.layoutDirection, .leftToRight)
                            }
                            .frame(width: Self.size)
                        }
                        .buttonStyle(.plain)
                        .zIndex(isCurrent ? 1 : 0)
                        .accessibilityLabel(T.reader.page(number: page.index + 1))
                    }
                }
                .scrollTargetLayout()
                .animation(.snappy(duration: 0.15), value: index)
            }
            .scrollPosition(id: Binding(get: { index }, set: { if let newIndex = $0 { index = newIndex } }), anchor: .center)
            .scrollTargetBehavior(.viewAligned)
            .scrollClipDisabled()
        }
        .frame(height: Self.size / 0.7 + 22)
        .padding(.top, Self.size / 0.7 * 0.2)
    }
}

private struct Thumbnail: View {
    let model: ReaderModel
    let page: ReaderPage
    let isCurrent: Bool
    @State private var image: UIImage?

    var body: some View {
        Color.primary.opacity(0.12)
            .aspectRatio(0.7, contentMode: .fit)
            .overlay { if let image { Image(uiImage: image).resizable().scaledToFill() } }
            .clipShape(.rect(cornerRadius: 6))
            // Around the page and not on it, as a white frame would be invisible on a white page.
            .overlay { if isCurrent { RoundedRectangle(cornerRadius: 9).strokeBorder(.primary, lineWidth: 2).padding(-4) } }
            .task {
                // Skips thumbnails that only scroll past. The size is large, as a tall page would shrink to a line otherwise.
                try? await Task.sleep(for: .seconds(0.12))
                while image == nil, !Task.isCancelled {
                    do { image = try await model.loader.thumbnail(page, pixels: 900) } catch {
                        guard error is CancellationError || (error as? URLError)?.code == .cancelled else { return }
                        try? await Task.sleep(for: .seconds(0.3))
                    }
                }
            }
    }
}
