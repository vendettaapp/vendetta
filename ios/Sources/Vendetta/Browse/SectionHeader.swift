import SwiftUI
import VendettaCore

// parity: page.selectors
struct SectionHeader: View {
    @Bindable var model: SectionModel
    @Environment(\.palette) private var palette
    @Environment(\.perform) private var perform
    @Environment(\.pageEditing) private var pageEditing

    var body: some View {
        let tabs = model.section.selectors.filter { $0.style == .tabs && isWide($0) }
        // What is short enough to stand next to the title.
        let small = model.section.selectors.filter { $0.style == .menu || $0.style == .tabs && !isWide($0) }
        let isStrip = palette.style.heading == .strip && hasTitle
        VStack(alignment: .leading, spacing: 10) {
            ForEach(model.section.selectors.filter { $0.style == .search }, id: \.id) { s in
                SelectorField(hint: s.options.first?.title ?? T.page.search, text: Binding(get: { model.selected[s.id] ?? "" }, set: { model.selected[s.id] = $0 }))
            }
            // More than a few choices have a row of their own from side to side. The others stand at the title where they fit, or in the row after.
            VStack(alignment: .leading, spacing: isStrip && palette.style.selector == .folder && !tabs.isEmpty ? 0 : 10) {
                if isStrip {
                    title.padding(.horizontal, Sizes.margin).padding(.vertical, 6).frame(maxWidth: .infinity, minHeight: 34, alignment: .leading)
                        .background(palette.card.overlay(palette.colorNamed(model.section.accent)?.opacity(0.12) ?? .clear))
                        .overlay(alignment: .leading) { if let accent = palette.colorNamed(model.section.accent) { accent.frame(width: 5) } }
                } else if hasTitle {
                    if small.isEmpty || !tabs.isEmpty { title.padding(.horizontal, Sizes.margin) } else {
                        ViewThatFits(in: .horizontal) {
                            HStack(spacing: 12) {
                                title.lineLimit(1).fixedSize()
                                Spacer(minLength: 0)
                                row(small)
                            }
                            .padding(.horizontal, Sizes.margin)
                            VStack(alignment: .leading, spacing: 8) {
                                title.padding(.horizontal, Sizes.margin)
                                Sideways { row(small) }
                            }
                        }
                    }
                }
                ForEach(tabs, id: \.id) { barSelector($0) }
            }
            if !small.isEmpty, isStrip || !hasTitle || !tabs.isEmpty { Sideways { row(small) } }
            ForEach(model.section.selectors.filter { $0.style == .chips }, id: \.id) { chipSelector($0) }
        }
    }

    /// "See all" only leaves its arrow when these stand in the same row.
    private var hasChoices: Bool {
        palette.style.heading != .strip && model.section.selectors.contains { $0.style == .menu || $0.style == .tabs && !isWide($0) }
    }
    private var hasTitle: Bool { model.section.title != nil || heading != nil }
    private var heading: VendettaCore.Selector? { model.section.selectors.first { $0.style == .heading } }

    @ViewBuilder private var title: some View {
        if hasTitle {
            VStack(alignment: .leading, spacing: 2) {
                HStack(alignment: .firstTextBaseline, spacing: 10) {
                    if let heading { headingSelector(heading) } else { name }
                    if palette.style.more == .link, !hasChoices, let action = model.section.seeAll {
                        Spacer(minLength: 0)
                        Button { perform(action) } label: {
                            HStack(spacing: 4) {
                                Text(T.page.seeAll)
                                Image(systemName: "arrow.right").font(.caption.bold())
                            }
                            .font(.subheadline.weight(.semibold)).foregroundStyle(palette.link).contentShape(.rect)
                        }
                        .buttonStyle(.plain)
                    }
                }
                if let subtitle = model.section.subtitle {
                    Text(subtitle).font(.subheadline).foregroundStyle(palette.muted)
                }
            }
            .font(palette.heading)
            .foregroundStyle(palette.text)
            .accessibilityAddTraits(.isHeader)
            .contextMenu { if let pageEditing { SectionMenu(section: model.section, page: pageEditing) } }
        }
    }

    @ViewBuilder private var name: some View {
        let text = Text(model.section.title ?? "") + Text(model.section.count.map { "  \($0)" } ?? "").font(.subheadline).foregroundStyle(palette.muted)
        if palette.style.more == .arrow || hasChoices, let action = model.section.seeAll {
            Button { perform(action) } label: {
                HStack(spacing: 4) {
                    text
                    if palette.style.more == .link {
                        Image(systemName: "arrow.right").font(.subheadline.bold()).foregroundStyle(palette.link)
                    } else {
                        Image(systemName: "chevron.right").font(.footnote.bold()).foregroundStyle(palette.muted)
                    }
                }
            }
            .buttonStyle(.plain)
            .accessibilityHint(T.page.showsAll)
        } else {
            text
        }
    }

    /// Two or more headings, one of which counts.
    private func headingSelector(_ s: VendettaCore.Selector) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 14) {
            ForEach(s.options, id: \.id) { option in
                let on = model.selected[s.id] == option.id
                Button { model.selected[s.id] = option.id } label: { Text(option.title).foregroundStyle(on ? palette.text : palette.muted.opacity(0.7)).contentShape(.rect) }
                    .buttonStyle(.plain)
                    .accessibilityAddTraits(on ? .isSelected : [])
            }
        }
        .selectionFeedback(model.selected)
    }

    private func chipSelector(_ s: VendettaCore.Selector) -> some View {
        Sideways {
            HStack(spacing: Sizes.chipGap) {
                ForEach(s.options.dropFirst(), id: \.id) { option in
                    let on = model.selected[s.id] == option.id
                    Button { model.selected[s.id] = on ? s.options.first?.id : option.id } label: { Text(option.title).chip(on: on, palette: palette) }
                        .buttonStyle(.plain)
                        .accessibilityAddTraits(on ? .isSelected : [])
                }
            }
            .padding(.vertical, 1)
        }
        .selectionFeedback(model.selected)
    }

    private func barSelector(_ s: VendettaCore.Selector) -> some View {
        let look = palette.style.selector, margin = look == .folder ? 0 : Sizes.margin
        let selected = Binding(get: { model.selected[s.id] ?? "" }, set: { model.selected[s.id] = $0 })
        return ViewThatFits(in: .horizontal) {
            ChoiceBar(choices: s.options, look: look, isFull: true, selected: selected).padding(.horizontal, margin)
            Sideways(margin: margin) { ChoiceBar(choices: s.options, look: look, selected: selected) }.background(look == .folder ? palette.card : .clear)
        }
        .selectionFeedback(model.selected)
    }

    private func isWide(_ s: VendettaCore.Selector) -> Bool { palette.style.selector == .folder || s.options.count > 3 }

    private func row(_ list: [VendettaCore.Selector]) -> some View {
        HStack(spacing: 8) {
            ForEach(list, id: \.id) { s in
                if s.style == .menu { menu(s) } else {
                    ChoiceBar(choices: s.options, look: palette.style.selector, selected: Binding(get: { model.selected[s.id] ?? "" }, set: { model.selected[s.id] = $0 }))
                        .selectionFeedback(model.selected)
                }
            }
        }
    }

    private func menu(_ s: VendettaCore.Selector) -> some View {
        Menu {
            Picker("", selection: Binding(get: { model.selected[s.id] ?? "" }, set: { model.selected[s.id] = $0 })) {
                ForEach(s.options, id: \.id) { Text($0.title).tag($0.id) }
            }
        } label: {
            HStack(spacing: 4) {
                Text(s.options.first { $0.id == model.selected[s.id] }?.title ?? "")
                Image(systemName: "chevron.up.chevron.down").font(.caption2.bold())
            }
            .chip(palette: palette)
        }
    }
}
