import SwiftUI
import VendettaCore

/// The logos of the sources a series is read with, or the way to link one.
// parity: series.source-button
struct SourcesButton: View {
    let model: SourceLinks
    /// By place and source.
    @State private var icons: [String: String] = [:]
    @Environment(AppModel.self) private var app

    private var links: [SourceLink] { model.all }

    var body: some View {
        if let current = links.first {
            Menu {
                // In a picker, the two texts of a source would be two choices.
                SwiftUI.Section(T.linking.readWith) {
                    ForEach(links, id: \.self) { link in
                        Toggle(isOn: Binding(get: { link == current }, set: { _ in model.link(link) })) {
                            Text(link.sourceName)
                            Text(link.title)
                        }
                    }
                }
                Button(T.linking.linkAnotherSource, systemImage: "plus") { model.isLinking = true }
                Menu(T.linking.unlink, systemImage: "minus.circle") {
                    ForEach(links, id: \.self) { link in Button(link.sourceName, role: .destructive) { model.unlink(link) } }
                }
            } label: {
                SourceLogos(links: links, icons: links.map { icons[key($0.backend, $0.source)] })
            }
            .accessibilityLabel(T.linking.readsWith(names: Texts.list(links.map(\.sourceName))))
            .task(id: links) { await loadIcons() }
        } else {
            Button(T.linking.linkSource, systemImage: "link") { model.isLinking = true }
        }
    }

    private func key(_ place: SourceBackend, _ source: String) -> String { "\(place) \(source)" }
    private func loadIcons() async {
        for place in Set(links.map(\.backend)) {
            // Without them there are still the initials.
            for source in (try? await app.core.readingSources(place: place)) ?? [] { icons[key(place, source.id)] = source.icon }
        }
    }
}

/// Circles that overlap, each with a gap cut into the one behind it.
private struct SourceLogos: View {
    let links: [SourceLink]
    let icons: [String?]
    private let size: CGFloat = 28
    private let step: CGFloat = 19
    private let gap: CGFloat = 2
    @Environment(\.verticalBarEdge) private var verticalBarEdge

    var body: some View {
        // A column of buttons is as wide as one.
        let count = min(links.count, verticalBarEdge == nil ? 3 : 1)
        ZStack(alignment: .leading) {
            ForEach(0..<count, id: \.self) { index in
                logo(index)
                    .overlay(alignment: .leading) {
                        if index > 0 {
                            Circle().frame(width: size + 2 * gap, height: size + 2 * gap).offset(x: -step - gap).blendMode(.destinationOut)
                        }
                    }
                    .compositingGroup()
                    .offset(x: CGFloat(index) * step)
            }
        }
        .frame(width: size + CGFloat(count - 1) * step, height: size, alignment: .leading)
    }

    private func logo(_ index: Int) -> some View {
        ZStack {
            let isOwn = links[index].backend == .localFiles
            Circle().fill(isOwn ? .blue : .gray)
            if isOwn {
                Image(systemName: "folder.fill").font(.system(size: size * 0.42, weight: .medium)).foregroundStyle(.white)
            } else if let icon = icons[index] {
                RemoteImage(icon, size: size)
            } else {
                Text(links[index].sourceName.prefix(1)).font(.footnote.bold()).foregroundStyle(.white)
            }
        }
        .frame(width: size, height: size)
        .clipShape(.circle)
    }
}
