import SwiftUI
import UniformTypeIdentifiers
import VendettaCore

/// Everything that the library can be exported as.
struct ExportScreen: View {
    @State private var backup: BackupFile?
    @State private var table: BackupFile?
    /// The library for another app, and what to say once it is saved.
    @State private var forMihon: BackupFile?
    @State private var mihonReport = ""
    @State private var report: String?
    @State private var error: CoreError?
    @Environment(AppModel.self) private var app
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            ThemedForm {
                SwiftUI.Section {
                    Button(T.backup.exportABackup) {
                        run { backup = BackupFile(data: try await app.core.runInBackground { try $0.exportBackup(createdAt: nil) }) }
                    }
                    .fileExporter(isPresented: isShown($backup), document: backup, contentType: .gzip, defaultFilename: BackupFolder.name(.now)) { saved($0, T.backup.theBackupWasSaved) }
                } footer: {
                    Text(T.backup.libraryCategoriesHistoryBookmarksSources).muted()
                }
                if app.library != nil, let tracker = app.tracker?.id {
                    // parity: backup.table
                    SwiftUI.Section {
                        Button(T.backup.exportATable) {
                            run { table = BackupFile(data: try await app.core.runInBackground { try $0.exportLibraryCsv(tracker: tracker) }) }
                        }
                        .fileExporter(isPresented: isShown($table), document: table, contentType: .commaSeparatedText, defaultFilename: BackupFolder.name(.now)) { saved($0, T.backup.theTableWasSaved) }
                    } footer: {
                        Text(T.backup.exportATableText).muted()
                    }
                    // parity: backup.mihon-export
                    SwiftUI.Section {
                        Button(T.backup.exportForMihon) {
                            run {
                                let export = try await app.core.runInBackground { try $0.exportForMihon(tracker: tracker) }
                                guard let data = export.data else { return report = export.report }
                                (forMihon, mihonReport) = (BackupFile(data: data), export.report)
                            }
                        }
                        .fileExporter(isPresented: isShown($forMihon), document: forMihon, contentType: .mihonBackup, defaultFilename: BackupFolder.name(.now)) { saved($0, mihonReport) }
                    } footer: {
                        Text(T.backup.exportForMihonText).muted()
                    }
                }
            }
            .navigationTitle(T.backup.exportTitle)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button(T.common.close) { dismiss() } } }
        }
        .alert(report ?? "", isPresented: Binding(get: { report != nil }, set: { if !$0 { report = nil } })) {}
        .alert(for: $error)
    }

    private func isShown(_ file: Binding<BackupFile?>) -> Binding<Bool> {
        Binding(get: { file.wrappedValue != nil }, set: { if !$0 { file.wrappedValue = nil } })
    }
    private func run(_ steps: @escaping () async throws -> Void) {
        Task { do { try await steps() } catch { self.error = error.core } }
    }
    private func saved(_ result: Result<URL, Error>, _ text: String) {
        switch result {
        case .success: report = text
        case .failure(let error): self.error = error.core
        }
    }
}
