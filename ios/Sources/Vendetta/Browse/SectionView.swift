import SwiftUI
import VendettaCore

// parity: page.sections
struct SectionView: View {
    @Bindable var model: SectionModel
    /// Lists only go on by themselves where nothing comes after them.
    var isLast = true
    @Environment(\.palette) private var palette

    var body: some View {
        content.environment(\.palette, palette.withStyle(style: model.section.style))
    }

    private var content: some View {
        VStack(alignment: .leading, spacing: 12) {
            if model.section.title != nil || !model.section.selectors.isEmpty { SectionHeader(model: model) }
            if let content = model.content {
                // Another choice fades in where the last one was.
                ZStack(alignment: .top) {
                    ComponentView(component: content, section: model.section.id)
                        .opacity(model.isLoading && !model.hasMore ? 0.6 : 1)
                        .id(model.contentSelection)
                        .transition(.opacity)
                }
                .animation(.easeInOut(duration: 0.2), value: model.contentSelection)
                if let cursor = model.cursor {
                    if isLast { MoreView(batch: cursor, isLoading: model.isLoading, error: model.moreError) { await model.loadMore() } } else { MoreButton(model: model) }
                } else if isLast {
                    HiddenButton(items: model.hidden)
                }
            } else if let error = model.error {
                ErrorView(error: error, compact: true) { await model.load() }
            } else if let shape = model.section.placeholder {
                PlaceholderView(shape: shape)
            }
        }
        .task(id: Loaded(model: ObjectIdentifier(model), selected: model.selected)) { await model.load() }
    }

    private struct Loaded: Equatable {
        let model: ObjectIdentifier
        let selected: [String: String]
    }
}

private struct MoreButton: View {
    let model: SectionModel
    @Environment(\.palette) private var palette

    var body: some View {
        if let error = model.moreError {
            ErrorView(error: error, compact: true) { await model.loadMore() }
        } else {
            Button { Task { await model.loadMore() } } label: {
                Text(model.isLoading ? T.page.loading : T.page.showMore).font(.subheadline.weight(.semibold)).foregroundStyle(palette.text)
                    .frame(maxWidth: .infinity, minHeight: 44).pill(prominent: false, palette: palette).contentShape(palette.control)
            }
            .buttonStyle(.plain)
            .disabled(model.isLoading)
            .padding(.horizontal, Sizes.margin)
        }
    }
}

/// Looks when the typing is done, not at every letter.
struct SelectorField: View {
    let hint: String
    @Binding var text: String
    @State private var typed = ""

    var body: some View {
        SearchField(hint: hint, text: $typed)
            .onSubmit { text = typed.trimmingCharacters(in: .whitespaces) }
            .onChange(of: typed) { if typed.isEmpty { text = "" } }
            .onAppear { typed = text }
    }
}
