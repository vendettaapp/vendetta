import SwiftUI
import VendettaCore

/// The user's own server that backups are copied to, and the backups on it.
// parity: backup.server
struct BackupServerScreen: View {
    @State private var server: BackupServer?
    /// Nil while they load.
    @State private var backups: [ServerBackup]?
    /// Why they couldn't be loaded.
    @State private var listError: CoreError?
    @State private var isLoaded = false
    @State private var download: Task<Void, Never>?
    @State private var isEditing = false
    /// Different each time the form opens. Otherwise it would still have what was typed before it was canceled, and the password.
    @State private var formNumber = 0
    @State private var isWorking = false
    @State private var confirmsStop = false
    @State private var openedBackup: OpenedBackup?
    /// A backup that needs a password first.
    @State private var sealedFile: SealedFile?
    /// Runs once the sheet with a backup is closed, because only then something else can be shown.
    @State private var actionAfterSheet: (() -> Void)?
    @State private var report: String?
    @State private var error: CoreError?
    @Environment(AppModel.self) private var app
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            ThemedForm {
                if let server, !isEditing {
                    details(server)
                    list
                } else if isLoaded {
                    BackupServerForm(server: server) {
                        isEditing = false
                        reload()
                        run {
                            try await app.core.copyBackupToServer(clock: Dates.clock)
                            reload()
                            await loadBackups()
                        }
                    }
                    .id(formNumber)
                }
            }
            .disabled(isWorking)
            .navigationTitle(T.backup.backupServer)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    // From the form, it goes back to the server that is connected.
                    if isEditing { Button(T.common.cancel) { isEditing = false } } else { Button(T.common.close) { dismiss() } }
                }
                ToolbarItem(placement: .primaryAction) { if isWorking { ProgressView() } }
            }
        }
        .onChange(of: isEditing || server == nil) { _, isOpen in if !isOpen { formNumber += 1 } }
        .task {
            reload()
            isLoaded = true
            if server != nil { await loadBackups() }
        }
        .onDisappear { download?.cancel() }
        .sheet(item: $openedBackup, onDismiss: sheetClosed) { backup in
            // Only the ones on this device can be exported from there.
            RestoreScreen(backup: backup, export: { _ in }, done: { text in actionAfterSheet = { report = text } })
        }
        .sheet(item: $sealedFile, onDismiss: sheetClosed) { file in
            BackupPasswordSheet(purpose: .open) { password in
                guard let backup = try await unseal(file.data, password) else { return false }
                actionAfterSheet = { openedBackup = backup }
                return true
            }
        }
        .alert(report ?? "", isPresented: Binding(get: { report != nil }, set: { if !$0 { report = nil } })) {}
        .alert(for: $error)
    }

    private func details(_ server: BackupServer) -> some View {
        SwiftUI.Section {
            LabeledContent(T.sources.address, value: displayUrl(url: server.url))
            if !server.userName.isEmpty { LabeledContent(T.sources.user, value: server.userName) }
            LabeledContent(T.backup.lastCopied, value: server.lastCopied.map(date) ?? T.backup.noneYet)
            Button(T.backup.testConnection) {
                run {
                    try await app.core.checkBackupServer()
                    report = T.backup.connectionWorks
                }
            }
            Button(T.backup.changeServer) { isEditing = true }
            Button(T.backup.stopCopying, role: .destructive) { confirmsStop = true }
                .confirmationDialog(T.backup.stopCopyingQuestion, isPresented: $confirmsStop, titleVisibility: .visible) {
                    Button(T.backup.stopCopying, role: .destructive) {
                        do { try app.core.disconnectBackupServer() } catch { self.error = error.core }
                        (self.server, backups) = (nil, nil)
                    }
                } message: { Text(T.backup.stopCopyingText) }
        } footer: {
            if let failure = server.failure { Text(T.backup.copyingFails(date: date(failure.since), reason: failure.reason)).muted() }
        }
    }
    private var list: some View {
        SwiftUI.Section {
            if let listError {
                Text(listError.sentences).muted()
                Button(T.common.tryAgain) { run { await loadBackups() } }
            } else if let backups {
                if backups.isEmpty { Text(T.backup.noneYet).muted() }
                ForEach(backups, id: \.name) { backup in
                    Button { download(backup) } label: {
                        LabeledContent(date(backup.createdAt), value: backup.size.map { Int64($0).formatted(.byteCount(style: .file).locale(Texts.locale)) } ?? "")
                    }
                    .foregroundStyle(Color.primary)
                }
            } else {
                ProgressView().frame(maxWidth: .infinity)
            }
        } header: {
            Text(T.backup.onTheServer).muted()
        } footer: {
            Text(T.backup.onTheServerText).muted()
        }
    }

    private func date(_ seconds: Int64) -> String { Date(timeIntervalSince1970: TimeInterval(seconds)).text(date: .abbreviated, time: .shortened) }
    private func reload() {
        do { server = try app.core.backupServer() } catch { self.error = error.core }
    }
    private func loadBackups() async {
        (backups, listError) = (nil, nil)
        do { backups = try await app.core.fetchServerBackups() } catch { listError = error.core }
    }
    private func download(_ backup: ServerBackup) {
        download = run {
            let data = try await app.core.fetchServerBackup(name: backup.name)
            let backup = try await unseal(data, nil)
            try Task.checkCancellation()
            if let backup { openedBackup = backup } else { sealedFile = SealedFile(data: data) }
        }
    }
    /// Nil if it needs another password.
    private func unseal(_ file: Data, _ password: String?) async throws -> OpenedBackup? {
        try await app.core.runInBackground { core in
            guard let backup = try core.unsealBackup(data: file, password: password) else { return nil }
            return OpenedBackup(data: backup, summary: try core.describeBackup(data: backup))
        }
    }
    private func sheetClosed() {
        actionAfterSheet?()
        actionAfterSheet = nil
    }
    @discardableResult
    private func run(_ steps: @escaping () async throws -> Void) -> Task<Void, Never> {
        isWorking = true
        return Task {
            do { try await steps() } catch { self.error = error.core }
            isWorking = false
        }
    }
}

private struct BackupServerForm: View {
    let server: BackupServer?
    let done: () -> Void
    @State private var address: String
    @State private var userName: String
    @State private var password = ""
    @State private var isBusy = false
    @State private var error: CoreError?
    @Environment(AppModel.self) private var app

    init(server: BackupServer?, done: @escaping () -> Void) {
        (self.server, self.done) = (server, done)
        _address = State(initialValue: server.map { displayUrl(url: $0.url) } ?? "")
        _userName = State(initialValue: server?.userName ?? "")
    }

    var body: some View {
        SwiftUI.Section {
            TextField(T.sources.address, text: $address, prompt: Text(verbatim: "cloud.example/remote.php/dav/files/me/Vendetta"))
                .keyboardType(.URL).textInputAutocapitalization(.never).autocorrectionDisabled()
            TextField(T.sources.user, text: $userName, prompt: Text(T.sources.user))
                .textContentType(.username).textInputAutocapitalization(.never).autocorrectionDisabled()
            SecureField(T.sources.password, text: $password, prompt: Text(server == nil ? T.sources.password : T.servers.unchanged)).textContentType(.password)
            Button(action: connect) {
                HStack {
                    Text(isBusy ? T.sources.connecting : T.sources.connect)
                    if isBusy { Spacer(); ProgressView() }
                }
            }
            .disabled(address.isEmpty || isBusy)
        } footer: {
            VStack(alignment: .leading, spacing: 8) {
                if let error { Text(error.sentences).foregroundStyle(.red) }
                // Android allows that, and warns.
                if isInsecureUrl(address: address) { Text(T.device.withoutHttpsOnlyServersOn).muted() }
                Text(T.backup.backupServerText).muted()
            }
        }
    }

    private func connect() {
        error = nil
        isBusy = true
        Task {
            do {
                try await app.core.connectBackupServer(entry: BackupServerInput(url: address, userName: userName, password: password))
                done()
            } catch { self.error = error.core }
            isBusy = false
        }
    }
}
