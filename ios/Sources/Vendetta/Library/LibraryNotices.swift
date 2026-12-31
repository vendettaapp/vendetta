import SwiftUI
import VendettaCore

/// What the user has to know about the library, above its series.
struct LibraryNotices: View {
    let tracker: Tracker
    let library: LibraryModel
    let isSelecting: Bool
    @Binding var showsPendingChanges: Bool
    @Binding var showsProblems: Bool
    @Binding var showsRemovedSeries: Bool
    @Environment(\.palette) private var palette

    var body: some View {
        if tracker.account == nil {
            LabelValueLayout(spacing: Sizes.gap) {
                Text(T.library.youreSignedOutChangesStay).font(.footnote).foregroundStyle(palette.muted).frame(maxWidth: .infinity, alignment: .leading)
                SignInButton(tracker: tracker) { Text(T.library.signIn) }.font(.footnote.bold())
            }
            .padding(.horizontal, Sizes.margin).padding(.bottom, 8)
        } else if library.pendingChangeCount > 0 {
            notice(T.library.changesWaiting(library.pendingChangeCount), "arrow.triangle.2.circlepath", progress: library.sendProgress) { showsPendingChanges = true }
                .task { await library.watchPendingChanges() }
        }
        if !library.refreshProblems.isEmpty, !isSelecting {
            notice(T.library.notRefreshed(library.refreshProblems.reduce(0) { $0 + $1.series.count }), "exclamationmark.circle") { showsProblems = true }
        }
        // parity: library.gone
        if !library.removedSeries.isEmpty, !isSelecting {
            notice(T.library.gone(library.removedSeries.count), "questionmark.circle") { showsRemovedSeries = true }
        }
    }

    private func notice(_ text: String, _ symbol: String, progress: SendProgress? = nil, open: @escaping () -> Void) -> some View {
        Button(action: open) {
            VStack(alignment: .leading, spacing: 8) {
                if let progress { SendProgressBar(progress: progress) }
                HStack(spacing: 6) {
                    Label(text, systemImage: symbol).monospacedDigit()
                    Image(systemName: "chevron.right").imageScale(.small).accessibilityHidden(true)
                }
            }
            .font(.footnote).foregroundStyle(palette.muted).contentShape(.rect)
        }
        .buttonStyle(.plain).padding(.horizontal, Sizes.margin).padding(.bottom, 8)
    }
}
