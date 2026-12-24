import SwiftUI
import VendettaCore

/// Everything that is the user's own, in one file.
// parity: settings.backup
struct BackupScreen: View {
    @State private var made: BackupFile?
    /// To show right away, when it was searched for.
    var row: String?
    @State private var kept: [KeptBackup] = []
    /// Of the folder that gets copies. Empty until it was found.
    @State private var folderName = BackupFolder.isChosen ? "" : nil
    @State private var picks: Picks?
    @State private var found: Found?
    @State private var isRestoring = false
    @State private var isOpening = false
    @State private var report: String?
    @State private var importing: Opened?
    @State private var error: CoreError?
    @Environment(AppModel.self) private var app

    private struct Opened: Identifiable {
        let file: ImportFile
        var id: ObjectIdentifier { ObjectIdentifier(file) }
    }
    private nonisolated struct Found: Sendable {
        let data: Data
        let summary: BackupSummary
    }

    var body: some View {
        SettingsForm(kind: .page(.backup), row: row) {
            folder
            SwiftUI.Section {
                ForEach(kept, id: \.madeAt) { backup in
                    Button { open(backup) } label: {
                        LabeledContent(Date(timeIntervalSince1970: TimeInterval(backup.madeAt)).text(date: .abbreviated, time: .shortened),
                                       value: Int64(backup.size).formatted(.byteCount(style: .file).locale(Texts.locale)))
                    }
                    .foregroundStyle(Color.primary)
                    .swipeActions { Button(T.common.delete, role: .destructive) { remove(backup) }.tint(.red) }
                    .contextMenu {
                        Button(T.backup.restore, systemImage: "arrow.counterclockwise") { open(backup) }
                        Button(T.backup.export, systemImage: "square.and.arrow.up") { export(backup) }
                        Button(T.common.delete, systemImage: "trash", role: .destructive) { remove(backup) }
                    }
                }
                Button(T.backup.backUpNow) {
                    work {
                        _ = try await app.core.away { try $0.keepBackup() }
                        await reload()
                        await BackupFolder.copy(app.core)
                    }
                }
            } header: { Text(T.backup.onThisDevice) }
            SwiftUI.Section {
                Button(T.backup.exportABackup) {
                    work { made = BackupFile(data: try await app.core.away { try $0.makeBackup() }) }
                }
                Button { picks = .backup } label: {
                    HStack {
                        Text(isRestoring ? T.backup.restoring : T.backup.restoreABackup)
                        if isRestoring { Spacer(); ProgressView() }
                    }
                }
                .disabled(isRestoring || isOpening)
            } footer: {
                Text(T.backup.libraryCategoriesHistoryBookmarksSources)
            }
            SwiftUI.Section {
                Button(T.backup.importFromAnotherApp) { picks = .backup }.disabled(app.library == nil || isRestoring || isOpening)
            } footer: {
                Text(app.library == nil ? T.backup.signInToATracker
                     : T.backup.takesTheSeriesProgressHistory)
            }
        }
        .fileExporter(isPresented: Binding(get: { made != nil }, set: { if !$0 { made = nil } }), document: made, contentType: .gzip,
                      defaultFilename: BackupFolder.name(made?.date ?? .now)) { result in
            switch result {
            case .success: report = T.backup.theBackupWasSaved
            case .failure(let error): self.error = error.core
            }
        }
        .background { FilePicker(picks: $picks) { $0 == .folder ? pickedFolder($1[0]) : picked($1[0]) } }
        .confirmationDialog(T.backup.restoreThisBackup, isPresented: Binding(get: { found != nil }, set: { if !$0 { found = nil } }), titleVisibility: .visible, presenting: found) { found in
            Button(T.backup.restore2) { restore(found.data) }
        } message: { Text(describe($0.summary)) }
        .sheet(item: $importing) { opened in
            if let tracker = app.tracker { ImportScreen(file: opened.file, tracker: tracker) { report = $0 } }
        }
        .task {
            await reload()
            if folderName != nil { folderName = await BackupFolder.name() }
        }
        .navigationTitle(T.backup.backup)
        .navigationBarTitleDisplayMode(.inline)
        .interactiveDismissDisabled(isRestoring)
        .alert(report ?? "", isPresented: Binding(get: { report != nil }, set: { if !$0 { report = nil } })) {}
        .alert(for: $error)
    }

    private var folder: some View {
        SwiftUI.Section {
            if let folderName {
                LabeledContent(T.backup.copiesGoTo, value: folderName)
                Button(T.backup.stopCopying, role: .destructive) {
                    BackupFolder.forget()
                    self.folderName = nil
                }
            } else {
                Button(T.backup.copyToAFolder) { picks = .folder }
            }
        } footer: {
            if folderName == nil { Text(T.backup.icloudDriveForExampleThen) }
        }
    }

    private func work(_ steps: @escaping () async throws -> Void) {
        Task { do { try await steps() } catch { self.error = error.core } }
    }
    private func reload() async { kept = (try? await app.core.away { $0.keptBackups() }) ?? [] }
    private func remove(_ backup: KeptBackup) {
        do { try app.core.removeKeptBackup(madeAt: backup.madeAt) } catch { self.error = error.core }
        kept.removeAll { $0.madeAt == backup.madeAt }
        work { await reload() }
    }
    private func export(_ backup: KeptBackup) {
        work { made = BackupFile(data: try await app.core.away { try $0.readKeptBackup(madeAt: backup.madeAt) }, date: Date(timeIntervalSince1970: TimeInterval(backup.madeAt))) }
    }
    private func open(_ backup: KeptBackup) {
        work {
            found = try await app.core.away { core in
                let data = try core.readKeptBackup(madeAt: backup.madeAt)
                return Found(data: data, summary: try core.describeBackup(data: data))
            }
        }
    }

    private func pickedFolder(_ url: URL) {
        do {
            let isScoped = url.startAccessingSecurityScopedResource()
            defer { if isScoped { url.stopAccessingSecurityScopedResource() } }
            guard try url.resourceValues(forKeys: [.isDirectoryKey]).isDirectory == true else {
                throw CoreError.Internal(reason: T.backup.thatIsAFileOpen)
            }
            try BackupFolder.choose(url)
            folderName = url.lastPathComponent
            work { await BackupFolder.copy(app.core) }
        } catch { self.error = error.core }
    }
    private func picked(_ url: URL) {
        isOpening = true
        Task {
            do {
                // Whichever button it was, the file says what it is.
                let (backup, other) = try await app.core.away { core in
                    let data = try Data(contentsOf: url)
                    if let summary = try? core.describeBackup(data: data) { return (Found(data: data, summary: summary) as Found?, nil as ImportFile?) }
                    return (nil, try core.openImport(data: data))
                }
                if let backup { found = backup }
                // It would have nowhere to go.
                if let other { if app.library == nil { report = T.backup.signInToATracker } else { importing = Opened(file: other) } }
            } catch { self.error = error.core }
            isOpening = false
        }
    }
    private func describe(_ summary: BackupSummary) -> String {
        let date = Date(timeIntervalSince1970: TimeInterval(summary.madeAt)).text(date: .long, time: .shortened)
        return [T.backup.describe(contents: Texts.list([
            T.counts.series(summary.series), T.counts.readChapters(summary.chapters), T.counts.linkedSources(summary.sources), T.counts.categories(summary.categories), T.counts.bookmarks(summary.bookmarks),
        ]), date: date), summary.warning].compactMap(\.self).joined(separator: "\n\n")
    }
    private func restore(_ data: Data) {
        isRestoring = true
        Task {
            do {
                // A way back.
                _ = try await app.core.away { try $0.keepBackup() }
                let failed = try await app.restore(data)
                await reload()
                report = failed.isEmpty ? T.backup.theBackupWasRestored : T.backup.restoredExcept + "\n" + failed.joined(separator: "\n")
            } catch { self.error = error.core }
            isRestoring = false
        }
    }
}
