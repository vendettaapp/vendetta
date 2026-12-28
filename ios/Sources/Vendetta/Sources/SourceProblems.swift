import SwiftUI
import VendettaCore

/// Sources that failed the last time, and those that series still need but that are gone.
// parity: sources.problems
struct SourceProblems: View {
    let place: SourceBackend
    let problems: [SourceProblem]
    let changed: () async -> Void
    /// Opens the screen that moves its series. Nothing without another source to move them to.
    var move: ((SourceProblem) -> Void)?
    /// Those that are being asked again.
    @State private var retryingSources: Set<String> = []
    @State private var sheet: AppSheet?
    @Environment(AppModel.self) private var app

    var body: some View {
        if !problems.isEmpty {
            SwiftUI.Section {
                ForEach(problems, id: \.source, content: row)
            } header: { Text(T.sources.problems) } footer: { Text(T.sources.problemsText) }
                .sheet(item: $sheet) { StartSheet(sheet: $0) }
        }
    }

    private func row(_ problem: SourceProblem) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            VStack(alignment: .leading, spacing: 2) {
                Text(problem.error.title)
                if !problem.error.text.isEmpty { Text(problem.error.text).font(.caption).foregroundStyle(.secondary) }
                if problem.seriesCount > 0 { Text(T.sources.neededBy(problem.seriesCount)).font(.caption).foregroundStyle(.secondary) }
            }
            // parity: sources.problems-ways
            HStack(spacing: 8) {
                if retryingSources.contains(problem.source) { ProgressView().frame(minHeight: 28) } else if let step = problem.error.suggestedAction, !opensThisScreen(step.target) {
                    Button(step.label) { sheet = step.target.take() }
                } else if !problem.isMissing {
                    Button(T.common.tryAgain) { retrySource(problem) }
                }
                if let move, problem.seriesCount > 0 { Button(T.sources.moveSeries) { move(problem) } }
            }
            .buttonStyle(.bordered).buttonBorderShape(.capsule).controlSize(.small)
        }
        .swipeActions { if !problem.isMissing { dismiss(problem).tint(.gray) } }
        .contextMenu { if !problem.isMissing { dismiss(problem) } }
    }

    /// Get Sources is right above, and the server's settings too.
    private func opensThisScreen(_ way: RecoveryTarget) -> Bool {
        switch way {
        case .sources, .server: true
        case .challenge, .website, .systemSettings, .downloads: false
        }
    }

    private func dismiss(_ problem: SourceProblem) -> some View {
        Button(T.sources.dismiss, systemImage: "xmark") {
            app.core.showErrors { try $0.dismissSourceProblem(place: place, source: problem.source) }
            Task { await changed() }
        }
    }

    private func retrySource(_ problem: SourceProblem) {
        retryingSources.insert(problem.source)
        Task {
            // It says itself how it went.
            try? await app.core.checkSource(place: place, source: problem.source)
            await changed()
            retryingSources.remove(problem.source)
        }
    }
}
