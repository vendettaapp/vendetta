import SwiftUI
import UniformTypeIdentifiers
import VendettaCore

/// A folder outside of the app that gets a copy of each backup, such as one in iCloud Drive.
// parity: backup.automatic
nonisolated enum BackupFolder {
    private static var key: String { Demo.key("backup.folder") }
    private static let prefix = "Vendetta "

    static func name(_ date: Date) -> String {
        let parts = Calendar(identifier: .gregorian).dateComponents([.year, .month, .day, .hour, .minute], from: date)
        return prefix + String(format: "%04d-%02d-%02d %02d.%02d", parts.year!, parts.month!, parts.day!, parts.hour!, parts.minute!)
    }

    static var hasCustomFolder: Bool { UserDefaults.standard.data(forKey: key) != nil }
    /// The name of the folder. If it is gone, the name it had. Nil if none was chosen. Finding it can take a while when it is in iCloud.
    @concurrent
    static func name() async -> String? {
        guard let data = UserDefaults.standard.data(forKey: key) else { return nil }
        return customFolder()?.lastPathComponent ?? URL.resourceValues(forKeys: [.nameKey], fromBookmarkData: data)?.name ?? ""
    }
    static func setCustomFolder(_ folder: URL) throws { UserDefaults.standard.set(try folder.bookmarkData(includingResourceValuesForKeys: [.nameKey]), forKey: key) }
    static func clearCustomFolder() { UserDefaults.standard.removeObject(forKey: key) }

    private static func customFolder() -> URL? {
        guard let data = UserDefaults.standard.data(forKey: key) else { return nil }
        var isStale = false
        guard let folder = try? URL(resolvingBookmarkData: data, bookmarkDataIsStale: &isStale) else { return nil }
        if isStale, folder.startAccessingSecurityScopedResource() {
            try? setCustomFolder(folder)
            folder.stopAccessingSecurityScopedResource()
        }
        return folder
    }

    /// Creates a backup when one is due.
    static func createBackupIfDue(_ core: Vendetta) {
        Task.detached(priority: .background) {
            do {
                if try core.createLocalBackupIfDue() != nil { await copyToCustomFolder(core) }
            } catch { Logbook.add(.problem, .backups, "The automatic backup failed: \(error.logText)") }
        }
    }

    /// Copies the newest regular backup to the folder. As many stay there as in the app.
    @concurrent
    static func copyToCustomFolder(_ core: Vendetta) async {
        guard hasCustomFolder, let newest = core.latestRegularBackup() else { return }
        let (limit, name) = (await MainActor.run { Int(AppSettings.shared.maxBackupCount) }, name(Date(timeIntervalSince1970: TimeInterval(newest.createdAt))) + ".gz")
        let folder = customFolder()
        let isScoped = folder?.startAccessingSecurityScopedResource() == true
        defer { if isScoped { folder?.stopAccessingSecurityScopedResource() } }
        do {
            let backup = try core.exportBackup(createdAt: newest.createdAt)
            guard let folder else { throw CocoaError(.fileNoSuchFile) }
            try backup.write(to: folder.appending(path: name), options: .atomic)
            try core.recordBackupCopy(error: nil)
        } catch {
            do { try core.recordBackupCopy(error: error.core) } catch { error.core.log() }
            return
        }
        guard let folder else { return }
        do {
            // Only deletes backups that the app has made. Their names use the local time, which can go back when traveling.
            let own = try FileManager.default.contentsOfDirectory(atPath: folder.path).filter { $0.wholeMatch(of: /Vendetta \d{4}-\d\d-\d\d \d\d\.\d\d\.gz/) != nil }
                .filter { $0 != name }
                .map { file in
                    let url = folder.appending(path: file)
                    return (url, (try? url.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate) ?? .distantPast)
                }
            for (old, _) in own.sorted(by: { $0.1 > $1.1 }).dropFirst(max(limit - 1, 0)) { try FileManager.default.removeItem(at: old) }
        } catch { Logbook.add(.warning, .backups, "Old copies of backups couldn't be deleted: \(error.logText)") }
    }
}

/// Gets copies of any files. SwiftUI's own picker asks for the original, which some places don't give.
enum PickerKind { case backup, files, folder }

struct FilePicker: UIViewControllerRepresentable {
    @Binding var picks: PickerKind?
    let picked: (PickerKind, [URL]) -> Void

    func makeUIViewController(context: Context) -> UIViewController { UIViewController() }
    func updateUIViewController(_ host: UIViewController, context: Context) {
        context.coordinator.parent = self
        guard let picks, host.presentedViewController == nil, context.coordinator.open == nil else { return }
        let picker = picks == .folder ? UIDocumentPickerViewController(forOpeningContentTypes: [.folder])
            : UIDocumentPickerViewController(forOpeningContentTypes: [.item], asCopy: true)
        picker.allowsMultipleSelection = picks == .files
        picker.delegate = context.coordinator
        context.coordinator.open = picks
        host.present(picker, animated: true)
    }
    func makeCoordinator() -> Coordinator { Coordinator(self) }

    final class Coordinator: NSObject, UIDocumentPickerDelegate {
        var parent: FilePicker
        var open: PickerKind?
        init(_ parent: FilePicker) { self.parent = parent }

        func documentPicker(_ controller: UIDocumentPickerViewController, didPickDocumentsAt urls: [URL]) {
            let picks = open
            close()
            // What comes next can only be shown once the picker is gone.
            if let picks, !urls.isEmpty { controller.dismiss(animated: true) { self.parent.picked(picks, urls) } }
        }
        func documentPickerWasCancelled(_ controller: UIDocumentPickerViewController) { close() }
        private func close() {
            open = nil
            parent.picks = nil
        }
    }
}

extension URL {
    /// What another app handed over. The system puts a copy where nothing else would ever remove it.
    nonisolated func copiedIntoApp() throws -> Data {
        let isScoped = startAccessingSecurityScopedResource()
        defer {
            if isScoped { stopAccessingSecurityScopedResource() }
            if deletingLastPathComponent().lastPathComponent == "Inbox" { try? FileManager.default.removeItem(at: self) }
        }
        return try Data(contentsOf: self)
    }
}

struct BackupFile: FileDocument {
    static let readableContentTypes = [UTType.gzip, .commaSeparatedText]
    let data: Data
    var date = Date.now

    init(data: Data, date: Date = .now) { (self.data, self.date) = (data, date) }
    init(configuration: ReadConfiguration) throws { data = configuration.file.regularFileContents ?? Data() }
    func fileWrapper(configuration: WriteConfiguration) throws -> FileWrapper { FileWrapper(regularFileWithContents: data) }
}
