import ImageIO
import SwiftUI
import UIKit
import UniformTypeIdentifiers

/// A picture on its way to another app.
nonisolated struct SharedImage: Identifiable {
    let id = UUID()
    let file: URL

    /// Named after what it is, because the name goes along.
    @concurrent
    static func writeFile(_ data: Data, name: String) async throws -> SharedImage {
        let kind = CGImageSourceCreateWithData(data as CFData, nil).flatMap(CGImageSourceGetType).flatMap { UTType($0 as String) }
        let file = URL.temporaryDirectory.appending(path: "\(name.replacing("/", with: "-")).\(kind?.preferredFilenameExtension ?? "jpg")")
        try data.write(to: file)
        return SharedImage(file: file)
    }
}

struct SharedImages: Identifiable {
    let id = UUID()
    let files: [URL]
}

// parity: reader.save
struct ShareSheet: UIViewControllerRepresentable {
    let files: [URL]
    func makeUIViewController(context: Context) -> UIActivityViewController { UIActivityViewController(activityItems: files, applicationActivities: nil) }
    func updateUIViewController(_ controller: UIActivityViewController, context: Context) {}
}
