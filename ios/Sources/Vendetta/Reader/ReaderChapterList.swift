import SwiftUI
import VendettaCore

/// All chapters, to go to another one.
struct ReaderChapterList: View {
    let model: ReaderModel
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            ScrollViewReader { proxy in
                ThemedList(model.chapters, id: \.id) { chapter in
                    let isCurrent = chapter.id == model.current.id
                    let isRead = model.isRead(chapter)
                    Button {
                        dismiss()
                        if !isCurrent { model.jump(to: chapter) }
                    } label: {
                        HStack {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(chapter.name).font(.subheadline.weight(.semibold))
                                if let title = chapter.subtitle { Text(title).font(.caption).foregroundStyle(.secondary).lineLimit(1) }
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
                }
                .listStyle(.plain)
                .onAppear { proxy.scrollTo(model.current.id, anchor: .center) }
            }
            .navigationTitle(T.reader.chapters)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button(T.common.done) { dismiss() } } }
        }
        .solidSheet()
    }
}
