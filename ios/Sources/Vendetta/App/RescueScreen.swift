import SwiftUI
import VendettaCore

/// Instead of the app, when the library can't be opened. Whatever is chosen, the file stays.
// parity: app.rescue
struct RecoveryScreen: View {
    let reason: String
    @State private var libraryCopy = localBackupsIn(dataDir: Demo.folder.path).first
    @State private var preUpdateDate = preUpdateLibraryDate(dataDir: Demo.folder.path)
    @State private var log: URL?
    @State private var isBusy = false
    @State private var isRestoring = false
    @State private var isGoingBack = false
    @State private var isStarting = false

    var body: some View {
        ContentUnavailableView {
            Label(T.app.vendettaCantOpenItsLibrary, systemImage: "externaldrive.badge.exclamationmark")
        } description: {
            Text(reason)
        } actions: {
            VStack(spacing: 10) {
                Button { run { await OpenLibrary.shared.reopenLibrary() } } label: { wideButton(isBusy ? T.page.trying : T.common.tryAgain) }.buttonStyle(.borderedProminent)
                Group {
                    if libraryCopy != nil { Button { isRestoring = true } label: { wideButton(T.app.restoreLastBackup) } }
                    if preUpdateDate != nil { Button { isGoingBack = true } label: { wideButton(T.app.beforeTheUpdate) } }
                    if let log { ShareLink(item: log) { wideButton(T.app.shareTheLog) } }
                    Button { isStarting = true } label: { wideButton(T.app.startNew) }
                }
                .buttonStyle(.bordered)
            }
            .controlSize(.large).frame(maxWidth: 360).disabled(isBusy)
        }
        .task { log = await Logbook.file(.plain) }
        .alert(libraryCopy.map { T.app.restoreQuestion(date: formatDate($0.createdAt)) } ?? "", isPresented: $isRestoring) {
            Button(T.common.cancel, role: .cancel) {}
            Button(T.backup.restore) { run { await OpenLibrary.shared.reopenLibrary(startsFresh: true, restoring: libraryCopy) } }
        } message: { Text(T.app.nothingIsDeleted) }
        .alert(preUpdateDate.map { T.app.beforeQuestion(date: formatDate($0)) } ?? "", isPresented: $isGoingBack) {
            Button(T.common.cancel, role: .cancel) {}
            Button(T.series.open) { run { await OpenLibrary.shared.reopenLibrary(restoresPreUpdate: true) } }
        } message: { Text(T.app.nothingIsDeleted) }
        .alert(T.app.startNewQuestion, isPresented: $isStarting) {
            Button(T.common.cancel, role: .cancel) {}
            Button(T.app.start) { run { await OpenLibrary.shared.reopenLibrary(startsFresh: true) } }
        } message: { Text(T.app.nothingIsDeleted) }
    }

    private func formatDate(_ time: Int64) -> String { Date(timeIntervalSince1970: TimeInterval(time)).text(date: .long, time: .shortened) }
    private func wideButton(_ title: String) -> some View { Text(title).frame(maxWidth: .infinity) }
    private func run(_ work: @escaping () async -> Void) {
        isBusy = true
        Task {
            await work()
            isBusy = false
        }
    }
}
