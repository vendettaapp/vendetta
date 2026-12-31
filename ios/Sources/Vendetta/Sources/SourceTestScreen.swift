import SwiftUI
import VendettaCore

/// How well each source works, with a test that asks them one after the other.
// parity: sources.test
struct SourceTestScreen: View {
    let place: SourceBackend
    @State private var sources: [SourceHealth]?
    /// The source that is asked right now.
    @State private var testedSource: String?
    @State private var test: Task<Void, Never>?
    @State private var sheet: AppSheet?
    @State private var error: CoreError?
    @Environment(AppModel.self) private var app
    @Environment(\.palette) private var palette

    var body: some View {
        ThemedList {
            if let sources {
                SwiftUI.Section {
                    if test == nil {
                        Button(T.health.start, systemImage: "play.fill") { start(sources.map(\.source)) }.disabled(sources.isEmpty)
                    } else {
                        Button(T.health.stop, systemImage: "stop.fill", action: stop)
                    }
                } footer: { Text(T.health.testText).muted() }
                SwiftUI.Section { ForEach(sources, id: \.source.id, content: row) }
            } else {
                ProgressView().frame(maxWidth: .infinity)
            }
        }
        .navigationTitle(T.health.testSources)
        .navigationBarTitleDisplayMode(.inline)
        .task { await load() }
        .onDisappear(perform: stop)
        .sheet(item: $sheet) { StartSheet(sheet: $0) }
        .alert(for: $error)
    }

    private func row(_ health: SourceHealth) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 8) {
                SourceLabel(source: health.source)
                Spacer(minLength: 0)
                if testedSource == health.source.id { ProgressView() } else { state(health) }
            }
            if let problem = health.error {
                Text(problem.summary).font(.caption).foregroundStyle(palette.muted)
            }
            ForEach(health.details, id: \.self) { Text($0).font(.caption).foregroundStyle(palette.muted) }
            if let step = health.error?.suggestedAction, step.target != .sources {
                Button(step.label) { sheet = step.target.take() }.buttonStyle(.bordered).buttonBorderShape(.capsule).controlSize(.small)
            }
        }
        .contentShape(.rect)
        .contextMenu { if test == nil { Button(T.common.tryAgain, systemImage: "arrow.clockwise") { start([health.source]) } } }
    }
    private func state(_ health: SourceHealth) -> some View {
        let (symbol, color): (String, Color) = switch health.state {
        case .unknown: ("circle.dashed", palette.muted)
        case .working: ("checkmark.circle.fill", .green)
        case .slow: ("tortoise.fill", .orange)
        case .needsCheck: ("person.fill.questionmark", .orange)
        case .failing: ("xmark.circle.fill", .red)
        }
        return HStack(spacing: 5) {
            Text(health.label).font(.caption).foregroundStyle(palette.muted)
            Image(systemName: symbol).foregroundStyle(color).accessibilityHidden(true)
        }
    }

    private func load() async {
        do { sources = try await app.core.sourceHealth(place: place) } catch { if !error.isCancellation { (self.error, sources) = (error.core, sources ?? []) } }
    }
    private func start(_ tested: [ReadingSource]) {
        test = Task {
            for source in tested where !Task.isCancelled {
                testedSource = source.id
                do {
                    let health = try await app.core.testSource(source: source)
                    if Task.isCancelled { return }
                    if let index = sources?.firstIndex(where: { $0.source.id == source.id }) { sources?[index] = health }
                } catch {
                    // The other sources wouldn't answer either, for instance without a connection.
                    if Task.isCancelled { return }
                    self.error = error.core
                    break
                }
            }
            (test, testedSource) = (nil, nil)
        }
    }
    private func stop() {
        test?.cancel()
        (test, testedSource) = (nil, nil)
    }
}
