import OSLog
import SwiftUI
import VendettaCore

/// This run's messages, to read or pass on.
struct LogScreen: View {
    @State private var lines: [String]?
    @Environment(\.palette) private var palette

    var body: some View {
        Group {
            if let lines, !lines.isEmpty {
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 6) {
                        ForEach(Array(lines.enumerated()), id: \.offset) { Text($1).font(.caption2.monospaced()).textSelection(.enabled) }
                    }
                    .padding(16)
                }
                .defaultScrollAnchor(.bottom)
            } else if lines != nil {
                ContentUnavailableView(T.settings.nothingLogged, systemImage: "text.alignleft")
            } else {
                ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
        .themedBackground(palette)
        .navigationTitle(T.settings.log)
        .navigationBarTitleDisplayMode(.inline)
        .toolbar { if let lines, !lines.isEmpty { ShareLink(item: lines.joined(separator: "\n")) } }
        .task { lines = await Self.read() }
    }

    @concurrent
    nonisolated private static func read() async -> [String] {
        guard let store = try? OSLogStore(scope: .currentProcessIdentifier),
              let entries = try? store.getEntries(matching: NSPredicate(format: "subsystem == %@", "party.cleo.vendetta")) else { return [] }
        return entries.suffix(2000).map { "\($0.date.formatted(date: .omitted, time: .standard)) \($0.composedMessage)" }
    }
}
