import ImageIO
import SwiftUI
import UIKit
import UniformTypeIdentifiers

/// A picture on its way to another app.
nonisolated struct SharedPicture: Identifiable {
    let id = UUID()
    let file: URL

    /// Named after what it is, because the name goes along.
    @concurrent
    static func make(_ data: Data, name: String) async throws -> SharedPicture {
        let kind = CGImageSourceCreateWithData(data as CFData, nil).flatMap(CGImageSourceGetType).flatMap { UTType($0 as String) }
        let file = URL.temporaryDirectory.appending(path: "\(name.replacing("/", with: "-")).\(kind?.preferredFilenameExtension ?? "jpg")")
        try data.write(to: file)
        return SharedPicture(file: file)
    }
}

struct ShareSheet: UIViewControllerRepresentable {
    let file: URL
    func makeUIViewController(context: Context) -> UIActivityViewController { UIActivityViewController(activityItems: [file], applicationActivities: nil) }
    func updateUIViewController(_ controller: UIActivityViewController, context: Context) {}
}
