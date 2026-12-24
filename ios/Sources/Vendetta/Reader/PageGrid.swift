import SwiftUI
import VendettaCore

/// Every page of the chapter, small.
// parity: reader.slider
struct PageGrid: View {
    let model: ReaderModel
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            ScrollViewReader { proxy in
                ScrollView {
                    LazyVGrid(columns: [GridItem(.adaptive(minimum: 100), spacing: 10)], spacing: 14) {
                        ForEach(model.current.pages, id: \.index) { page in
                            Button {
                                dismiss()
                                model.skim(to: page.index)
                            } label: {
                                VStack(spacing: 4) {
                                    Thumbnail(model: model, page: page, isCurrent: page.index == model.page)
                                    Text("\(page.index + 1)").font(.caption.monospacedDigit().weight(page.index == model.page ? .bold : .regular))
                                }
                            }
                            .buttonStyle(.plain)
                            .accessibilityLabel(T.reader.page(number: page.index + 1))
                        }
                    }
                    .padding(16)
                }
                .task {
                    // The sheet has no size before that, and a grid doesn't know where its rows are.
                    try? await Task.sleep(for: .seconds(0.05))
                    proxy.scrollTo(model.page, anchor: .center)
                }
            }
            .navigationTitle(T.reader.pages)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button(T.common.done) { dismiss() } } }
        }
        .solidSheet()
    }
}

/// The pages above the slider. Dragging them goes through the chapter as the slider does.
// parity: reader.scrub
struct PageStrip: View {
    let model: ReaderModel
    @Binding var index: Int?
    @State private var width: CGFloat = 0
    private static let size: CGFloat = 60

    var body: some View {
        Sideways(margin: max((width - Self.size) / 2, 0)) {
            LazyHStack(alignment: .bottom, spacing: 12) {
                ForEach(model.current.pages, id: \.index) { page in
                    let isCurrent = page.index == index
                    Button { withAnimation(.snappy) { index = page.index } } label: {
                        VStack(spacing: 6) {
                            Thumbnail(model: model, page: page, isCurrent: isCurrent)
                                .scaleEffect(isCurrent ? 1.2 : 1, anchor: .bottom)
                            Text(isCurrent ? "\(page.index + 1) / \(model.current.pages.count)" : "\(page.index + 1)")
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
        .scrollPosition(id: Binding(get: { index }, set: { if let new = $0 { index = new } }), anchor: .center)
        .scrollTargetBehavior(.viewAligned)
        .scrollClipDisabled()
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width = $0 }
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
            .overlay { if isCurrent { RoundedRectangle(cornerRadius: 6).strokeBorder(.primary, lineWidth: 2) } }
            .task {
                // Most only fly past. A long page would shrink to a line, so its height is allowed more.
                try? await Task.sleep(for: .seconds(0.12))
                while image == nil, !Task.isCancelled {
                    do { image = try await model.store.thumbnail(page, pixels: 900) } catch {
                        guard error is CancellationError || (error as? URLError)?.code == .cancelled else { return }
                        try? await Task.sleep(for: .seconds(0.3))
                    }
                }
            }
    }
}
