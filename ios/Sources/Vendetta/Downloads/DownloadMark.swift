import SwiftUI
import VendettaCore

extension DownloadState {
    var isLoading: Bool { if case .downloading = self { true } else { false } }
    var isWaiting: Bool { if case .queued = self { true } else { false } }
    /// What went wrong, or what is in the way.
    var problem: ErrorDetails? {
        switch self {
        case .queued(let why): why
        case .failed(let why): why
        case .completed, .downloading: nil
        }
    }
}

/// What a download is doing, next to its chapter.
struct DownloadMark: View {
    let state: DownloadState
    private static let size: CGFloat = 18
    @Environment(\.palette) private var palette

    var body: some View {
        switch state {
        case .completed: mark("arrow.down.circle.fill", T.downloads.downloaded, palette.muted)
        case .queued: mark("arrow.down.circle.dotted", T.downloads.waitingToDownload, palette.muted)
        case .downloading(let done, let pages): ring(Double(done) / Double(max(pages, 1))).accessibilityLabel(pages == 0 ? T.downloads.downloading : T.downloads.downloadingPages(pages, done: done))
        case .failed: mark("exclamationmark.circle", T.downloads.couldntBeDownloaded, .red)
        }
    }

    private func mark(_ name: String, _ label: String, _ color: Color) -> some View {
        Image(systemName: name).resizable().scaledToFit().frame(width: Self.size, height: Self.size).foregroundStyle(color).accessibilityLabel(label)
    }
    // parity: chapters.download-ring
    private func ring(_ part: Double) -> some View {
        Image(systemName: "arrow.down").font(.system(size: Self.size * 0.5, weight: .bold)).foregroundStyle(palette.link)
            .frame(width: Self.size, height: Self.size)
            .background { Circle().inset(by: 1).stroke(palette.muted.opacity(0.3), lineWidth: 2) }
            .overlay { Circle().inset(by: 1).trim(from: 0, to: part).stroke(palette.link, style: .init(lineWidth: 2, lineCap: .round)).rotationEffect(.degrees(-90)) }
            .animation(.easeOut(duration: 0.3), value: part)
            .accessibilityElement()
    }
}

/// Several chapters of a series at once, and what should always be here.
// parity: series.download, series.keep-ready
struct DownloadMenu: View {
    let model: ChapterListModel
    @Binding var autoDownload: AutoDownload

    var body: some View {
        Menu(T.chapters.downloadIt, systemImage: "arrow.down.circle") {
            ForEach(model.batches, id: \.label) { batch in Button(batch.label) { model.download((model.chapters ?? []).filter { batch.chapters.contains($0.id) }) } }
            Divider()
            Picker(T.chapters.alwaysKeepReady, systemImage: "tray.and.arrow.down", selection: $autoDownload) { ForEach(AutoDownload.allCases, id: \.self) { Text(Texts.observed($0.label())) } }.pickerStyle(.menu)
        }
    }
}
