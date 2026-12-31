import SwiftUI
import VendettaCore

/// Everything that is the user's own, in one file.
// parity: settings.backup
struct BackupScreen: View {
    @State private var exportedBackup: BackupFile?
    @State private var isExporting = false
    /// To show right away, when it was searched for.
    var row: String?
    @State private var localBackups: [LocalBackup] = []
    @State private var setAsideLibraries: [SetAsideLibrary] = []
    @State private var openedLibrary: SetAsideLibrary?
    /// Runs once the sheet with a backup is closed, because only then something else can be shown.
    @State private var actionAfterSheet: (() -> Void)?
    /// Of the folder that gets copies. Empty until it was found.
    @State private var folderName = BackupFolder.hasCustomFolder ? "" : nil
    @State private var automaticFailure: BackupFailure?
    @State private var copyFailure: BackupFailure?
    @State private var server: BackupServer?
    @State private var isShowingServer = false
    @State private var confirmsStop = false
    @State private var pickerKind: PickerKind?
    @State private var openedBackup: OpenedBackup?
    /// A file that needs a password first.
    @State private var sealedFile: SealedFile?
    @State private var hasPassword = false
    @State private var isSettingPassword = false
    @State private var isOpening = false
    @State private var report: String?
    /// Extensions that an import was missing. The report asks about them.
    @State private var availableExtensions: [String] = []
    @State private var importing: OpenedImport?
    @State private var importer: AccountImporterInfo?
    @State private var error: CoreError?
    @Environment(AppModel.self) private var app

    private struct OpenedImport: Identifiable {
        let file: ImportFile
        var id: ObjectIdentifier { ObjectIdentifier(file) }
    }
    private nonisolated enum PickedFile: Sendable {
        case sealed(Data)
        case backup(OpenedBackup)
        case library(ImportFile)
    }

    var body: some View {
        SettingsForm(kind: .page(.backup), row: row) {
            folder
            SwiftUI.Section {
                ForEach(localBackups, id: \.createdAt) { backup in
                    // The rest of what can be done with it is on the page that this opens.
                    Button { open(backup) } label: {
                        LabeledContent {
                            Text(Int64(backup.size).formatted(.byteCount(style: .file).locale(Texts.locale)))
                        } label: {
                            Text(Date(timeIntervalSince1970: TimeInterval(backup.createdAt)).text(date: .abbreviated, time: .shortened))
                            if let label = backup.label { Text(label) }
                        }
                    }
                    .foregroundStyle(Color.primary)
                    .swipeActions { Button(T.common.delete, role: .destructive) { remove(backup) }.tint(.red) }
                }
                Button(T.backup.backUpNow) {
                    run {
                        _ = try await app.core.runInBackground { try $0.createLocalBackup() }
                        await reload()
                        try await copyOutside()
                    }
                }
            } header: {
                Text(T.backup.onThisDevice).muted()
            } footer: {
                // parity: backup.failed-automatic
                if let automaticFailure { Text(T.backup.automaticBackupsFail(date: startDate(of: automaticFailure), reason: automaticFailure.reason)).muted() }
            }
            // parity: backup.earlier-libraries
            if !setAsideLibraries.isEmpty {
                SwiftUI.Section {
                    ForEach(setAsideLibraries) { library in
                        Button { openedLibrary = library } label: {
                            LabeledContent {
                                Text(Int64(library.size).formatted(.byteCount(style: .file).locale(Texts.locale)))
                            } label: {
                                Text(library.date)
                                Text(library.detail)
                            }
                        }
                        .foregroundStyle(Color.primary)
                    }
                } header: {
                    Text(T.backup.earlierLibraries).muted()
                } footer: {
                    Text(T.backup.earlierLibrariesText).muted()
                }
            }
            SwiftUI.Section {
                Button(T.backup.export) { isExporting = true }
                Button(T.backup.restoreABackup) { pickerKind = .backup }.disabled(isOpening)
                Button { isSettingPassword = true } label: { LabeledContent(T.backup.backupPassword, value: hasPassword ? T.settings.on : T.settings.off) }
                    .foregroundStyle(Color.primary)
            } footer: {
                Text(T.backup.restoringAdds).muted()
            }
            SwiftUI.Section {
                Group {
                    Button(T.backup.importFromAnotherApp) { pickerKind = .backup }
                    ForEach(accountImporters()) { account in
                        Button(T.backup.importFromAccount(name: account.name)) { importer = account }
                    }
                    Button(T.backup.importACopiedList) {
                        guard let text = UIPasteboard.general.string else { return report = T.backup.nothingWasCopied }
                        readPickedFile { Data(text.utf8) }
                    }
                }
                .disabled(app.library == nil || isOpening)
            } footer: {
                Text(app.library == nil ? T.backup.signInToATracker
                     : T.backup.takesTheSeriesProgressHistory).muted()
            }
        }
        .fileExporter(isPresented: Binding(get: { exportedBackup != nil }, set: { if !$0 { exportedBackup = nil } }), document: exportedBackup, contentType: .gzip,
                      defaultFilename: BackupFolder.name(exportedBackup?.date ?? .now)) { saved($0, T.backup.theBackupWasSaved) }
        .background { FilePicker(picks: $pickerKind) { pickerKind, urls in if pickerKind == .folder { pickedFolder(urls[0]) } else { readPickedFile { try urls[0].backupContents() } } } }
        .sheet(item: $openedBackup) {
            actionAfterSheet?()
            actionAfterSheet = nil
        } content: { backup in
            RestoreScreen(backup: backup, export: { backup in actionAfterSheet = { export(backup) } }) { text in
                actionAfterSheet = {
                    report = text
                    run { await reload() }
                }
            }
        }
        .sheet(item: $openedLibrary) { library in
            EarlierLibraryScreen(library: library) { setAsideLibraries.removeAll { $0.id == library.id } }
        }
        .sheet(isPresented: $isExporting) { ExportScreen() }
        .sheet(isPresented: $isShowingServer, onDismiss: { run { await reload() } }) { BackupServerScreen() }
        .sheet(isPresented: $isSettingPassword) {
            BackupPasswordSheet(purpose: .set(remove: hasPassword ? { try setPassword(nil) } : nil)) { password in
                try setPassword(password)
                return true
            }
        }
        .sheet(item: $sealedFile) {
            actionAfterSheet?()
            actionAfterSheet = nil
        } content: { file in
            BackupPasswordSheet(purpose: .open) { password in
                guard let backup = try await app.core.runInBackground({ try $0.unsealBackup(data: file.data, password: password) }) else { return false }
                actionAfterSheet = { readPickedFile { backup } }
                return true
            }
        }
        .sheet(item: $importing) { opened in
            if let tracker = app.tracker { ImportScreen(file: opened.file, tracker: tracker) { (report, availableExtensions) = ($0, $1) } }
        }
        .sheet(item: $importer) { importer in
            if let tracker = app.tracker { AccountImport(importer: importer, tracker: tracker) { (report, availableExtensions) = ($0, $1) } }
        }
        .task {
            await reload()
            hasPassword = (try? app.core.hasBackupPassword()) == true
            if folderName != nil { folderName = await BackupFolder.name() }
        }
        // parity: backup.opened
        .task(id: app.fileToOpen) {
            guard let file = app.fileToOpen else { return }
            app.fileToOpen = nil
            readPickedFile { try file.copiedIntoApp() }
        }
        .navigationTitle(T.backup.backup)
        .navigationBarTitleDisplayMode(.inline)
        .alert(report ?? "", isPresented: Binding(get: { report != nil }, set: { if !$0 { report = nil } })) {
            // parity: backup.missing-sources
            if !availableExtensions.isEmpty {
                Button(T.linking.getSources) { installExtensions(availableExtensions) }
                Button(T.community.notNow, role: .cancel) { availableExtensions = [] }
            }
        }
        .alert(for: $error)
    }

    private var folder: some View {
        SwiftUI.Section {
            if let folderName {
                LabeledContent(T.backup.copiesGoTo, value: folderName)
                Button(T.backup.stopCopying, role: .destructive) { confirmsStop = true }
                    .confirmationDialog(T.backup.stopCopyingQuestion, isPresented: $confirmsStop, titleVisibility: .visible) {
                        Button(T.backup.stopCopying, role: .destructive) {
                            BackupFolder.clearCustomFolder()
                            self.folderName = nil
                            run { try app.core.recordBackupCopy(error: nil) }
                        }
                    } message: { Text(T.backup.stopCopyingText) }
            } else {
                Button(T.backup.copyToAFolder) { pickerKind = .folder }
            }
            // parity: backup.server
            if let server {
                Button { isShowingServer = true } label: { LabeledContent(T.backup.backupServer, value: URL(string: server.url)?.host() ?? "") }
                    .foregroundStyle(Color.primary)
            } else {
                Button(T.backup.copyToAServer) { isShowingServer = true }
            }
        } footer: {
            // parity: backup.failed-copies
            VStack(alignment: .leading, spacing: 8) {
                if folderName == nil {
                    Text(T.backup.icloudDriveForExampleThen).muted()
                } else if let copyFailure {
                    Text(T.backup.copyingFails(date: startDate(of: copyFailure), reason: copyFailure.reason)).muted()
                }
                if let failure = server?.failure { Text(T.backup.copyingFails(date: startDate(of: failure), reason: failure.reason)).muted() }
            }
        }
    }

    private func startDate(of failure: BackupFailure) -> String {
        Date(timeIntervalSince1970: TimeInterval(failure.since)).text(date: .abbreviated, time: .shortened)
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
    private func reload() async {
        localBackups = (try? await app.core.runInBackground { $0.localBackups() }) ?? []
        setAsideLibraries = (try? await app.core.runInBackground { $0.setAsideLibraries() }) ?? []
        automaticFailure = try? app.core.automaticBackupFailure()
        copyFailure = try? app.core.backupCopyFailure()
        server = try? app.core.backupServer()
    }
    private func copyToFolder() async {
        await BackupFolder.copyToCustomFolder(app.core)
        copyFailure = try? app.core.backupCopyFailure()
    }
    /// After a new backup, or when the copies have to be made again.
    private func copyOutside() async throws {
        await copyToFolder()
        try await app.core.copyBackupToServer(clock: Dates.clock)
        server = try app.core.backupServer()
    }
    private func remove(_ backup: LocalBackup) {
        do { try app.core.removeLocalBackup(madeAt: backup.createdAt) } catch { self.error = error.core }
        localBackups.removeAll { $0.createdAt == backup.createdAt }
        run { await reload() }
    }
    private func export(_ backup: OpenedBackup) {
        run {
            let file = try await app.core.runInBackground { try $0.sealBackup(backup: backup.data) }
            exportedBackup = BackupFile(data: file, date: Date(timeIntervalSince1970: TimeInterval(backup.summary.createdAt)))
        }
    }
    private func open(_ backup: LocalBackup) {
        run {
            try await open(app.core.runInBackground { try $0.readLocalBackup(madeAt: backup.createdAt) }) { remove(backup) }
        }
    }
    private func open(_ data: Data, delete: @escaping @MainActor @Sendable () -> Void) async throws {
        openedBackup = OpenedBackup(data: data, summary: try await app.core.runInBackground { try $0.describeBackup(data: data) }, delete: delete)
    }

    private func setPassword(_ password: String?) throws {
        try app.core.setBackupPassword(password: password)
        hasPassword = password != nil
        // The latest copies are replaced by ones that open with the new password.
        run { try await copyOutside() }
    }
    private func pickedFolder(_ url: URL) {
        do {
            let isScoped = url.startAccessingSecurityScopedResource()
            defer { if isScoped { url.stopAccessingSecurityScopedResource() } }
            guard try url.resourceValues(forKeys: [.isDirectoryKey]).isDirectory == true else {
                throw CoreError.Internal(reason: T.backup.thatIsAFileOpen)
            }
            try BackupFolder.setCustomFolder(url)
            try app.core.recordBackupCopy(error: nil)
            copyFailure = nil
            folderName = url.lastPathComponent
            run { await copyToFolder() }
        } catch { self.error = error.core }
    }
    private func installExtensions(_ sources: [String]) {
        availableExtensions = []
        isOpening = true
        Task {
            do {
                try await app.core.installExtensions(packages: sources)
                report = T.import.gotSources
            } catch { self.error = error.core }
            app.linksChanged()
            isOpening = false
        }
    }
    /// A backup of any kind, or a list.
    private func readPickedFile(_ read: @escaping @Sendable () throws -> Data) {
        isOpening = true
        Task {
            do {
                // Whichever button it was, the file says what it is.
                let file = try await app.core.runInBackground { core -> PickedFile in
                    let data = try read()
                    guard let backup = try core.unsealBackup(data: data, password: nil) else { return .sealed(data) }
                    if let summary = try? core.describeBackup(data: backup) { return .backup(OpenedBackup(data: backup, summary: summary)) }
                    return .library(try core.openImport(data: backup))
                }
                switch file {
                case .sealed(let data): sealedFile = SealedFile(data: data)
                case .backup(let backup): openedBackup = backup
                // It would have nowhere to go.
                case .library(let file): if app.library == nil { report = T.backup.signInToATracker } else { importing = OpenedImport(file: file) }
                }
            } catch { self.error = error.core }
            isOpening = false
        }
    }
}

extension LocalBackup: Identifiable {
    public var id: Int64 { createdAt }
}
