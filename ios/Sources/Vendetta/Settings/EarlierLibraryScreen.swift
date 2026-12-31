import SwiftUI
import UniformTypeIdentifiers
import VendettaCore

/// What can be done with a library that was set aside.
// parity: backup.earlier-libraries
struct EarlierLibraryScreen: View {
    let library: SetAsideLibrary
    let deleted: () -> Void
    @State private var exportedLibrary: BackupFile?
    @State private var isWorking = false
    @State private var confirmsDeletion = false
    @State private var report: String?
    @State private var error: CoreError?
    @Environment(AppModel.self) private var app
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            ThemedForm {
                SwiftUI.Section {
                    if library.isReadable {
                        Button(T.backup.openThisLibrary) { OpenLibrary.shared.openSetAsideLibrary(library.setAsideAt) }
                    }
                    Button(T.backup.export, action: export)
                    Button(T.common.delete, role: .destructive) { confirmsDeletion = true }
                        .confirmationDialog(T.backup.deleteLibraryText, isPresented: $confirmsDeletion, titleVisibility: .visible) {
                            Button(T.common.delete, role: .destructive, action: delete)
                        }
                } header: {
                    Text(library.detail).muted()
                } footer: {
                    Text(library.isReadable ? T.backup.openThisLibraryText : T.backup.damagedLibraryText).muted()
                }
            }
            .disabled(isWorking)
            .navigationTitle(library.date)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button(T.common.close) { dismiss() }.disabled(isWorking) }
                ToolbarItem(placement: .primaryAction) { if isWorking { ProgressView() } }
            }
        }
        .interactiveDismissDisabled(isWorking)
        .fileExporter(isPresented: Binding(get: { exportedLibrary != nil }, set: { if !$0 { exportedLibrary = nil } }), document: exportedLibrary,
                      contentType: library.isReadable ? .gzip : .libraryFile, defaultFilename: BackupFolder.name(library.day)) { result in
            switch result {
            case .success: report = T.backup.theLibraryWasSaved
            case .failure(let error): self.error = error.core
            }
        }
        .alert(report ?? "", isPresented: Binding(get: { report != nil }, set: { if !$0 { report = nil } })) {}
        .alert(for: $error)
    }

    private func export() {
        run {
            let at = library.setAsideAt
            exportedLibrary = BackupFile(data: try await app.core.runInBackground { try $0.exportSetAsideLibrary(setAsideAt: at) })
        }
    }
    private func delete() {
        run {
            let at = library.setAsideAt
            try await app.core.runInBackground { try $0.removeSetAsideLibrary(setAsideAt: at) }
            deleted()
            dismiss()
        }
    }
    private func run(_ steps: @escaping () async throws -> Void) {
        isWorking = true
        Task {
            do { try await steps() } catch { self.error = error.core }
            isWorking = false
        }
    }
}

extension SetAsideLibrary: Identifiable {
    public var id: Int64 { setAsideAt }
    var day: Date { Date(timeIntervalSince1970: TimeInterval(setAsideAt)) }
    var date: String { day.text(date: .abbreviated, time: .shortened) }
}
