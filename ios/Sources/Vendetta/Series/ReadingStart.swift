import Foundation
import VendettaCore

/// Where reading goes on. The list of chapters knows, and the button for it is higher up.
@Observable
final class ReadingStart {
    /// Nil while there is nothing to read, or nothing to read it with.
    private(set) var label: String?
    @ObservationIgnored private var make: (() -> ReaderModel)?
    var reading: ReaderModel?
    /// Those that can be downloaded, newest first.
    private(set) var chapters: [Chapter] = []
    @ObservationIgnored private(set) var download: ([String]) -> Void = { _ in }

    func offer(_ label: String?, chapters: [Chapter], download: @escaping ([String]) -> Void, _ make: (() -> ReaderModel)? = nil) {
        (self.label, self.chapters, self.download, self.make) = (label, chapters, download, make)
    }
    func open() { reading = make?() }
}
