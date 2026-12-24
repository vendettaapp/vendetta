import SwiftUI
import VendettaCore

/// What a download is doing, next to its chapter.
struct DownloadMark: View {
    let state: DownloadState
    private static let size: CGFloat = 18
    @Environment(\.palette) private var palette

    var body: some View {
        switch state {
        case .done: mark("arrow.down.circle.fill", T.downloads.downloaded, palette.muted)
        case .waiting: mark("arrow.down.circle.dotted", T.downloads.waitingToDownload, palette.muted)
        case .loading(let done, let pages): ring(Double(done) / Double(max(pages, 1))).accessibilityLabel(T.downloads.downloadingPages(pages, done: done))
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
    let tracker: String
    let series: String
    let start: ReadingStart
    @Binding var ready: KeepReady
    @State private var batches = Remembered<Key, [DownloadBatch]>()
    @Environment(AppModel.self) private var app

    private struct Key: Equatable {
        let chapters: [String]
        let readings, downloads: Int
    }

    var body: some View {
        let key = Key(chapters: start.chapters.map(\.id), readings: app.readings, downloads: app.downloads.states(tracker, series).count)
        let found = batches.value(for: key) { start.chapters.isEmpty ? [] : (try? app.core.downloadBatches(tracker: tracker, series: series, chapters: start.chapters)) ?? [] }
        Menu(T.chapters.downloadIt, systemImage: "arrow.down.circle") {
            ForEach(found, id: \.label) { batch in Button(batch.label) { start.download(batch.chapters) } }
            Divider()
            Picker(T.chapters.alwaysKeepReady, systemImage: "tray.and.arrow.down", selection: $ready) { ForEach(KeepReady.allCases, id: \.self) { Text(Texts.said($0.label())) } }.pickerStyle(.menu)
        }
    }
}
