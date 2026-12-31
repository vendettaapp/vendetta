import SwiftUI
import VendettaCore

/// Series that couldn't be refreshed, by source and reason.
// parity: library.refresh-problems
struct RefreshProblemsScreen: View {
    let library: LibraryModel
    let open: (SeriesItem) -> Void
    @State private var isRetrying = false
    @State private var sheet: AppSheet?
    @Environment(\.dismiss) private var dismiss
    @Environment(\.palette) private var palette

    var body: some View {
        NavigationStack {
            ThemedList {
                SwiftUI.Section {
                    Button(T.library.tryAgain) { tryAgain() }.disabled(isRetrying)
                }
                ForEach(library.refreshProblems, id: \.self, content: section)
            }
            .navigationTitle(T.library.notRefreshedTitle)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button(T.common.done) { dismiss() } } }
        }
        .tint(palette.link)
        .opaqueSheet()
        .sheet(item: $sheet) { StartSheet(sheet: $0) }
        .onChange(of: library.refreshProblems.isEmpty) { _, isEmpty in if isEmpty { dismiss() } }
    }

    private func tryAgain(after check: String? = nil) {
        isRetrying = true
        Task {
            await SiteCheck.shared.open(check.flatMap(URL.init))
            await library.refresh(force: true)
            isRetrying = false
        }
    }

    private func section(_ problem: RefreshProblem) -> some View {
        SwiftUI.Section {
            if let step = problem.suggestedAction {
                Button(step.label) {
                    // After the check, the series can be refreshed.
                    if case .challenge(let check) = step.target { tryAgain(after: check) } else { sheet = step.target.take() }
                }
                .disabled(isRetrying)
            }
            ForEach(problem.series, id: \.id) { item in
                Button {
                    dismiss()
                    open(item)
                } label: {
                    HStack(spacing: Sizes.gap) {
                        Cover(url: item.cover, width: Sizes.cover, isMature: item.mature)
                        Text(item.title).font(.subheadline.weight(.semibold)).lineLimit(2).multilineTextAlignment(.leading)
                        Spacer(minLength: 0)
                    }
                    .contentShape(.rect)
                }
                .buttonStyle(.plain)
            }
        } header: { Text(problem.sourceName).muted() } footer: { Text(problem.reason).muted() }
    }
}
