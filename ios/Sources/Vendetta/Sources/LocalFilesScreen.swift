import SwiftUI
import VendettaCore

/// Comics that the user has as files.
// parity: sources.files
struct LocalFilesScreen: View {
    @State private var picks: PickerKind?
    @State private var removing: LocalFileSeries?
    @State private var error: CoreError?
    @Environment(AppModel.self) private var app

    var body: some View {
        let files = app.files
        ThemedList {
            SwiftUI.Section {
                if let progress = files.progress {
                    HStack {
                        Text(progress.total == 0 ? T.files.looking : T.files.adding(number: progress.number, total: progress.total)).monospacedDigit()
                        Spacer()
                        ProgressView()
                    }
                } else {
                    Button(T.files.addFiles, systemImage: "doc.badge.plus") { picks = .files }
                    Button(T.files.addFolder, systemImage: "folder.badge.plus") { picks = .folder }
                }
            } footer: {
                Text(T.files.help).muted()
            }
            if !files.all.isEmpty {
                SwiftUI.Section(T.counts.series(files.all.count)) { ForEach(files.all, id: \.id, content: row) }
            }
        }
        .animation(.default, value: files.all.map(\.id))
        .background { FilePicker(picks: $picks) { $0 == .folder ? files.add(folder: $1[0]) : files.add($1) } }
        .navigationTitle(T.files.files)
        .navigationBarTitleDisplayMode(.inline)
        .alert(files.report?.text.title ?? "", isPresented: Binding(get: { files.report != nil }, set: { if !$0 { files.report = nil } }), presenting: files.report) { report in
            if let series = report.series { Button(T.downloads.openSeries) { app.show(source: series) } }
            Button(T.common.ok, role: .cancel) {}
        } message: { if let text = $0.text.text { Text(text) } }
        .confirmation($removing, { T.files.deleteQuestion(name: $0.title) }, message: T.files.deleteText, button: T.common.delete) { series in
            do { try files.remove(series) } catch { self.error = error.core }
        }
        .alert(for: $error)
    }

    private func row(_ series: LocalFileSeries) -> some View {
        NavigationLink { LocalSeriesScreen(id: series.id) } label: {
            HStack(spacing: Sizes.gap) {
                Cover(url: series.cover, width: Sizes.cover)
                VStack(alignment: .leading, spacing: Sizes.lines) {
                    Text(series.title).font(.subheadline.weight(.semibold)).lineLimit(2)
                    Text("\(T.counts.chapters(series.chapters.count)) · \(size(series.size))").font(.footnote).muted()
                }
            }
        }
        // Without the role: with it, the row leaves at once and comes back while the question is open.
        .swipeActions { Button(T.common.delete) { removing = series }.tint(.red) }
        .contextMenu {
            Button(T.downloads.openSeries, systemImage: "book") { app.show(source: series.listedId) }
            RemoveButton(T.common.delete) { removing = series }
        }
    }
}

/// One series of them.
private struct LocalSeriesScreen: View {
    let id: String
    @State private var title = ""
    @State private var isRenaming = false
    @State private var removing: LocalFileSeries?
    @State private var error: CoreError?
    @Environment(AppModel.self) private var app
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        let series = app.files.all.first { $0.id == id }
        ThemedList {
            if let series {
                SwiftUI.Section {
                    Button(T.downloads.openSeries, systemImage: "book") { app.show(source: series.listedId) }
                    Button(T.files.rename, systemImage: "pencil") { (title, isRenaming) = (series.title, true) }
                } footer: {
                    Text(T.files.renameText).muted()
                }
                SwiftUI.Section(T.counts.chapters(series.chapters.count)) {
                    ForEach(series.chapters, id: \.id) { chapter in
                        LabeledContent(chapter.name, value: size(chapter.size))
                            .swipeActions { Button(T.common.delete, role: .destructive) { remove(chapter, series) }.tint(.red) }
                            .contextMenu { RemoveButton(T.common.delete) { remove(chapter, series) } }
                    }
                }
                SwiftUI.Section { Button(T.files.deleteSeries, role: .destructive) { removing = series } }
            }
        }
        .navigationTitle(series?.title ?? "")
        .navigationBarTitleDisplayMode(.inline)
        // Deleted, or part of another one now.
        .onChange(of: series == nil) { if series == nil { dismiss() } }
        .alert(T.files.rename, isPresented: $isRenaming) {
            TextField(T.files.rename, text: $title)
            Button(T.common.save) { if let series { work { try app.files.rename(series, to: title) } } }
            Button(T.common.cancel, role: .cancel) {}
        }
        .confirmation($removing, { T.files.deleteQuestion(name: $0.title) }, message: T.files.deleteText, button: T.common.delete) { series in work { try app.files.remove(series) } }
        .alert(for: $error)
    }

    private func remove(_ chapter: LocalFile, _ series: LocalFileSeries) { work { try app.files.remove(series, chapters: [chapter.id]) } }
    private func work(_ steps: () throws -> Void) { do { try steps() } catch { self.error = error.core } }
}

private func size(_ bytes: UInt64) -> String { Int64(bytes).formatted(.byteCount(style: .file).locale(Texts.locale)) }
