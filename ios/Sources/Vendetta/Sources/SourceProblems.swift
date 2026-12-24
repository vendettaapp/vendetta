import SwiftUI
import VendettaCore

/// Sources that failed the last time, and those that series still need but that are gone.
// parity: sources.problems
struct SourceProblems: View {
    let place: SourcePlace
    let problems: [SourceProblem]
    let changed: () async -> Void
    /// Those that are being asked again.
    @State private var trying: Set<String> = []
    @Environment(AppModel.self) private var app

    var body: some View {
        if !problems.isEmpty {
            SwiftUI.Section {
                ForEach(problems, id: \.source, content: row)
            } header: { Text(T.sources.problems) } footer: { Text(T.sources.problemsText) }
        }
    }

    private func row(_ problem: SourceProblem) -> some View {
        HStack(spacing: 12) {
            VStack(alignment: .leading, spacing: 2) {
                Text(problem.name)
                Text(problem.reason).font(.caption).foregroundStyle(.secondary).lineLimit(3)
                if problem.series > 0 { Text(T.sources.neededBy(problem.series)).font(.caption).foregroundStyle(.secondary) }
            }
            Spacer(minLength: 0)
            if !problem.isMissing {
                if trying.contains(problem.source) { ProgressView() } else {
                    Button(T.common.tryAgain) { check(problem) }.buttonStyle(.bordered).buttonBorderShape(.capsule).controlSize(.small)
                }
            }
        }
        .swipeActions { if !problem.isMissing { dismiss(problem).tint(.gray) } }
        .contextMenu { if !problem.isMissing { dismiss(problem) } }
    }

    private func dismiss(_ problem: SourceProblem) -> some View {
        Button(T.sources.dismiss, systemImage: "xmark") {
            app.core.attempt { try $0.forgetSourceProblem(place: place, source: problem.source) }
            Task { await changed() }
        }
    }

    private func check(_ problem: SourceProblem) {
        trying.insert(problem.source)
        Task {
            // It says itself how it went.
            try? await app.core.checkSource(place: place, source: problem.source)
            await changed()
            trying.remove(problem.source)
        }
    }
}
