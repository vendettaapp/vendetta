import Foundation

/// The folder that the app and its widgets share. Both need the same app group for it, which can be renamed or missing, depending on how the app was signed.
public struct WidgetFolder: Sendable {
    private static let group = "group.party.cleo.vendetta"
    private let containerUrl: URL

    /// Nil when this copy of the app has no such group.
    public static let appGroup: WidgetFolder? = {
        // A group that has nothing to do with this app could be open to others of the same signer.
        let names = [group] + Profile.current.groups.filter { $0.contains("party.cleo.vendetta") }.sorted()
        guard let shared = names.lazy.compactMap({ FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: $0) }).first else { return nil }
        return WidgetFolder(containerUrl: shared.appending(path: "widgets", directoryHint: .isDirectory))
    }()

    private func file(_ name: WidgetName) -> URL { containerUrl.appending(path: "\(name.rawValue).json") }

    public func page(_ name: WidgetName) -> WidgetPage? {
        (try? Data(contentsOf: file(name))).flatMap { try? JSONDecoder().decode(WidgetPage.self, from: $0) }
    }
    public func write(_ page: WidgetPage, for name: WidgetName) throws {
        try FileManager.default.createDirectory(at: containerUrl, withIntermediateDirectories: true)
        try JSONEncoder().encode(page).write(to: file(name), options: .atomic)
    }
    public func remove(_ name: WidgetName) { try? FileManager.default.removeItem(at: file(name)) }

    public func cover(_ name: String) -> URL { containerUrl.appending(path: name) }
    public func has(_ cover: String) -> Bool { FileManager.default.fileExists(atPath: self.cover(cover).path) }
    /// Covers that no widget shows anymore don't stay behind.
    public func remove(except covers: Set<String>) {
        for file in (try? FileManager.default.contentsOfDirectory(at: containerUrl, includingPropertiesForKeys: nil)) ?? []
        where file.pathExtension != "json" && !covers.contains(file.lastPathComponent) { try? FileManager.default.removeItem(at: file) }
    }
}
