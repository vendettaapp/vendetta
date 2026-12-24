import SwiftUI
import UIKit
import VendettaCore

/// All covers of a series, large, to look at, share or use.
// parity: series.covers, series.own-cover
struct CoverViewer: View {
    let tracker: Tracker
    let series: String
    let title: String
    /// The one that shows now.
    let current: String?
    let changed: () -> Void

    @State private var covers: [SeriesCover] = []
    @State private var selected = ""
    @State private var own: String?
    @State private var shared: SharedPicture?
    @State private var error: CoreError?
    @Environment(\.dismiss) private var dismiss
    @Environment(AppModel.self) private var app

    var body: some View {
        NavigationStack {
            TabView(selection: $selected) {
                ForEach(covers, id: \.image) { ZoomableImage(cover: $0).tag($0.image).ignoresSafeArea(edges: .horizontal) }
            }
            .tabViewStyle(.page(indexDisplayMode: .never))
            .safeAreaInset(edge: .bottom, spacing: 12) { controls }
            .background(.black)
            .navigationTitle(title)
            .navigationBarTitleDisplayMode(.inline)
            .toolbarBackground(.hidden, for: .navigationBar)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button(T.common.close, systemImage: "xmark") { dismiss() } }
                ToolbarItem(placement: .primaryAction) { Button(T.covers.shareOrSave, systemImage: "square.and.arrow.up") { Task { await share() } } }
            }
        }
        .preferredColorScheme(.dark)
        .tint(.white)
        .sheet(item: $shared) { ShareSheet(file: $0.file).presentationDetents([.medium, .large]) }
        .alert(for: $error)
        .task { await load() }
    }

    private var shown: SeriesCover? { covers.first { $0.image == selected } }
    private func isUsed(_ cover: SeriesCover) -> Bool {
        let used = own ?? current
        return used == cover.thumbnail ?? cover.image || used == cover.image
    }

    private var controls: some View {
        VStack(spacing: 12) {
            if let label = shown?.label { Text(label).font(.subheadline.weight(.semibold)).lineLimit(1) }
            if covers.count > 1 { strip }
            if let shown { useButton(shown).padding(.horizontal, Sizes.margin) }
        }
        .foregroundStyle(.white)
        .padding(.bottom, 8)
    }

    private var strip: some View {
        ScrollViewReader { proxy in
            Sideways {
                LazyHStack(spacing: 8) {
                    ForEach(covers, id: \.image) { cover in
                        Button { withAnimation { selected = cover.image } } label: {
                            Cover(url: cover.thumbnail ?? cover.image, width: 48)
                                .opacity(cover.image == selected ? 1 : 0.5)
                                .overlay(alignment: .topTrailing) {
                                    if isUsed(cover) { Image(systemName: "checkmark.circle.fill").font(.caption).foregroundStyle(.white, .blue).padding(3) }
                                }
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel(cover.label ?? T.covers.cover)
                        .accessibilityAddTraits(cover.image == selected ? .isSelected : [])
                    }
                }
                // Few of them stand in the middle.
                .frame(minWidth: UIScreen.main.bounds.width - 2 * Sizes.margin)
            }
            .frame(height: 72)
            .onChange(of: selected, initial: true) { withAnimation { proxy.scrollTo(selected, anchor: .center) } }
        }
    }

    @ViewBuilder
    private func useButton(_ cover: SeriesCover) -> some View {
        let used = isUsed(cover)
        Button {
            use(used ? nil : cover.thumbnail ?? cover.image)
        } label: {
            Text(!used ? T.covers.useAsCover : own == nil ? T.covers.inUse : T.covers.backToTheUsualCover)
                .font(.subheadline.weight(.semibold)).frame(maxWidth: .infinity, minHeight: 44).pill(prominent: false, palette: Palette()).contentShape(.capsule)
        }
        .buttonStyle(.plain)
        .disabled(used && own == nil)
    }

    private func use(_ cover: String?) {
        do {
            try app.core.setOwnCover(tracker: tracker.id, series: series, cover: cover)
            own = cover
            app.coversChanged()
            changed()
            // A picture of their own is gone once another one is used.
            if cover == nil { dismiss() } else if cover?.hasPrefix("file:") == false { covers.removeAll { $0.image.hasPrefix("file:") } }
        } catch { self.error = error.core }
    }

    private func load() async {
        own = try? app.core.ownCover(tracker: tracker.id, series: series)
        if let current { show([SeriesCover(image: current, thumbnail: nil, label: nil)]) }
        do {
            let all = try await app.core.covers(tracker: tracker.id, series: series)
            if !all.isEmpty { show(all) }
        } catch {
            // The one it had is still there to look at.
            if !error.isCancellation, covers.isEmpty { self.error = error.core }
        }
    }
    private func show(_ all: [SeriesCover]) {
        covers = all
        selected = (all.first(where: isUsed) ?? all[0]).image
    }

    private func share() async {
        guard let shown, let url = URL(string: shown.image) else { return }
        do {
            let data = try await ImageLoader.shared.data(url)
            shared = try await SharedPicture.make(data, name: [title, shown.label].compactMap(\.self).joined(separator: " "))
        } catch { self.error = error.core }
    }
}
