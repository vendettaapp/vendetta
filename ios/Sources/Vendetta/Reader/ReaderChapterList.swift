import SwiftUI
import VendettaCore

/// Shows all chapters to jump to another one.
struct ReaderChapterList: View {
    let model: ReaderModel
    @State private var text = ""
    @Environment(\.dismiss) private var dismiss
    @Environment(\.palette) private var palette
    @Environment(\.verticalBarEdge) private var verticalBarEdge

    var body: some View {
        NavigationStack {
            ScrollViewReader { proxy in
                ThemedList(found, id: \.id) { chapter in
                    let isCurrent = chapter.id == model.current.id
                    let isRead = model.isRead(chapter)
                    Button { open(chapter) } label: {
                        HStack {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(chapter.name).font(.subheadline.weight(.semibold))
                                if let title = model.title(of: chapter) { Text(title).font(.caption).foregroundStyle(.secondary).lineLimit(1) }
                            }
                            .opacity(isRead && !isCurrent ? 0.5 : 1)
                            Spacer()
                            if isCurrent {
                                Image(systemName: "book.fill").accessibilityLabel(T.reader.openNow)
                            } else if isRead {
                                Image(systemName: "checkmark").font(.caption.bold()).foregroundStyle(.secondary).accessibilityLabel(T.reader.isRead)
                            }
                        }
                        .contentShape(.rect)
                    }
                    .foregroundStyle(.primary)
                    // The box of a row would end before the sheet does.
                    .listRowBackground(verticalBarEdge == nil ? palette.group : .clear)
                }
                .listStyle(.plain)
                .opens(at: model.current.id, proxy)
            }
            .searchable(text: $text, placement: .navigationBarDrawer(displayMode: .always), prompt: T.reader.findAChapter)
            .autocorrectionDisabled()
            .onSubmit(of: .search) { if let first = found.first { open(first) } }
            .overlay { if found.isEmpty { ContentUnavailableView.search(text: text) } }
            .navigationTitle(T.reader.chapters)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button(T.common.done) { dismiss() } } }
        }
        .opaqueSheet()
    }

    // parity: reader.find-chapter
    private var found: [Chapter] { model.chapters(matching: text) }
    private func open(_ chapter: Chapter) {
        dismiss()
        if chapter.id != model.current.id { model.jump(to: chapter) }
    }
}
