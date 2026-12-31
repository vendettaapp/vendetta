import SwiftUI
import VendettaCore

/// A backup that was opened from a file, or one that the app keeps, on this device or the server.
nonisolated struct OpenedBackup: Identifiable, Sendable {
    let id = UUID()
    let data: Data
    let summary: BackupSummary
    /// Only for one that the app keeps. A file that the user picked can't be deleted.
    var delete: (@MainActor @Sendable () -> Void)?
}

/// A file that needs a password first.
struct SealedFile: Identifiable {
    let id = UUID()
    let data: Data
}

/// What a backup contains, to choose what of it to restore, and everything else that can be done with one that the app keeps.
// parity: backup.parts
struct RestoreScreen: View {
    let backup: OpenedBackup
    let export: (OpenedBackup) -> Void
    /// Gets the text to show afterwards.
    let done: (String) -> Void
    @State private var disabledParts: Set<BackupPart> = []
    @State private var isRestoring = false
    @State private var isComparing = false
    @State private var confirmsDeletion = false
    @State private var error: CoreError?
    @Environment(AppModel.self) private var app
    @Environment(\.palette) private var palette
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        let summary = backup.summary
        let date = Date(timeIntervalSince1970: TimeInterval(summary.createdAt)).text(date: .long, time: .shortened)
        NavigationStack {
            ThemedForm {
                // parity: backup.preview
                SwiftUI.Section {
                    ForEach(summary.parts, id: \.part) { part in
                        Toggle(isOn: Binding(get: { !disabledParts.contains(part.part) }, set: { _ in disabledParts.formSymmetricDifference([part.part]) })) {
                            VStack(alignment: .leading, spacing: Sizes.lines) {
                                Text(part.label)
                                if !part.detail.isEmpty { Text(part.detail).font(.footnote).foregroundStyle(palette.muted) }
                            }
                        }
                    }
                } header: { Text(date).muted() } footer: { if !summary.note.isEmpty { Text(summary.note).muted() } }
                if let delete = backup.delete {
                    SwiftUI.Section {
                        Button(T.backup.whatChangedSince) { isComparing = true }
                        Button(T.backup.export) {
                            export(backup)
                            dismiss()
                        }
                        Button(T.common.delete, role: .destructive) { confirmsDeletion = true }
                            .confirmationDialog(date, isPresented: $confirmsDeletion, titleVisibility: .visible) {
                                Button(T.common.delete, role: .destructive) {
                                    delete()
                                    dismiss()
                                }
                            }
                    }
                }
            }
            .disabled(isRestoring)
            .navigationTitle(T.backup.backup)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button(T.common.cancel) { dismiss() }.disabled(isRestoring) }
                ToolbarItem(placement: .confirmationAction) {
                    if isRestoring { ProgressView() } else { Button(T.backup.restore, action: restore).disabled(disabledParts.count == summary.parts.count) }
                }
            }
        }
        .interactiveDismissDisabled(isRestoring)
        .sheet(isPresented: $isComparing) {
            BackupDifferencesScreen(backup: backup.data, done: finish)
        }
        .alert(for: $error)
    }

    private func finish(_ report: String) {
        done(report)
        dismiss()
    }
    private func restore() {
        isRestoring = true
        Task {
            do {
                let failed = try await app.restore(backup.data, parts: backup.summary.parts.map(\.part).filter { !disabledParts.contains($0) })
                finish(failed.isEmpty ? T.backup.theBackupWasRestored : T.backup.restoredExcept + "\n" + failed.joined(separator: "\n"))
            } catch { self.error = error.core }
            isRestoring = false
        }
    }
}
