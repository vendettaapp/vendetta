import SwiftUI
import VendettaCore

/// The logos of the sources a series is read with, or the way to link one.
// parity: series.source-button
struct SourcesButton: View {
    let links: [SourceLink]
    let link: () -> Void
    let prefer: (SourceLink) -> Void
    let unlink: (SourceLink) -> Void
    /// By place and source.
    @State private var icons: [String: String] = [:]
    @Environment(AppModel.self) private var app

    var body: some View {
        if let current = links.first {
            Menu {
                Picker(T.linking.readWith, selection: Binding(get: { current }, set: prefer)) {
                    ForEach(links, id: \.self) { link in
                        Text(link.sourceName)
                        Text(link.title)
                    }
                }
                .pickerStyle(.inline)
                Button(T.linking.linkAnotherSource, systemImage: "plus", action: link)
                Menu(T.linking.unlink, systemImage: "minus.circle") {
                    ForEach(links, id: \.self) { link in Button(link.sourceName, role: .destructive) { unlink(link) } }
                }
            } label: {
                SourceLogos(links: links, icons: links.map { icons[key($0.place, $0.source)] })
            }
            .accessibilityLabel(T.linking.readsWith(names: Texts.list(links.map(\.sourceName))))
            .task(id: links) { await loadIcons() }
        } else {
            Button(T.linking.linkSource, systemImage: "link", action: link)
        }
    }

    private func key(_ place: SourcePlace, _ source: String) -> String { "\(place) \(source)" }
    private func loadIcons() async {
        for place in Set(links.map(\.place)) {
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

    var body: some View {
        let count = min(links.count, 3)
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
            let isOwn = links[index].place == .files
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
