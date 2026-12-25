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

    static var isChosen: Bool { UserDefaults.standard.data(forKey: key) != nil }
    /// Nil also when it is gone. Finding it can take a while when it is in iCloud.
    @concurrent
    static func name() async -> String? { url()?.lastPathComponent }
    static func choose(_ url: URL) throws { UserDefaults.standard.set(try url.bookmarkData(), forKey: key) }
    static func forget() { UserDefaults.standard.removeObject(forKey: key) }

    private static func url() -> URL? {
        guard let data = UserDefaults.standard.data(forKey: key) else { return nil }
        var isStale = false
        guard let url = try? URL(resolvingBookmarkData: data, bookmarkDataIsStale: &isStale) else { return nil }
        if isStale, url.startAccessingSecurityScopedResource() {
            try? choose(url)
            url.stopAccessingSecurityScopedResource()
        }
        return url
    }

    /// Makes one when it is time.
    static func run(_ core: Vendetta) {
        Task.detached(priority: .background) {
            do {
                if try core.keepBackupIfDue() != nil { await copy(core) }
            } catch { Device.logger.error("no backup: \(error, privacy: .public)") }
        }
    }

    /// The folder gets the newest one, and as many stay there as in the app.
    @concurrent
    static func copy(_ core: Vendetta) async {
        guard let folder = url(), let newest = core.keptBackups().first else { return }
        let (limit, name) = (await MainActor.run { Int(AppSettings.shared.backupsKept) }, name(Date(timeIntervalSince1970: TimeInterval(newest.madeAt))) + ".gz")
        let isScoped = folder.startAccessingSecurityScopedResource()
        defer { if isScoped { folder.stopAccessingSecurityScopedResource() } }
        do {
            try core.readKeptBackup(madeAt: newest.madeAt).write(to: folder.appending(path: name), options: .atomic)
            // Only what this made. Names go by the local time, which can go back when travelling.
            let own = try FileManager.default.contentsOfDirectory(atPath: folder.path).filter { $0.wholeMatch(of: /Vendetta \d{4}-\d\d-\d\d \d\d\.\d\d\.gz/) != nil }
                .filter { $0 != name }
                .map { file in
                    let url = folder.appending(path: file)
                    return (url, (try? url.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate) ?? .distantPast)
                }
            for (old, _) in own.sorted(by: { $0.1 > $1.1 }).dropFirst(max(limit - 1, 0)) { try FileManager.default.removeItem(at: old) }
        } catch { Device.logger.error("couldn't copy the backup: \(error, privacy: .public)") }
    }
}

/// Gets copies of any files. SwiftUI's own picker asks for the original, which some places don't give.
enum Picks { case backup, files, folder }

struct FilePicker: UIViewControllerRepresentable {
    @Binding var picks: Picks?
    let picked: (Picks, [URL]) -> Void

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
        var open: Picks?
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

struct BackupFile: FileDocument {
    static let readableContentTypes = [UTType.gzip]
    let data: Data
    var date = Date.now

    init(data: Data, date: Date = .now) { (self.data, self.date) = (data, date) }
    init(configuration: ReadConfiguration) throws { data = configuration.file.regularFileContents ?? Data() }
    func fileWrapper(configuration: WriteConfiguration) throws -> FileWrapper { FileWrapper(regularFileWithContents: data) }
}
