import SwiftUI
import VendettaCore

/// Like the one that the system puts into bars, for the page itself.
struct SearchField: View {
    let hint: String
    @Binding var text: String
    @FocusState private var isTyping: Bool
    @Environment(\.palette) private var palette

    var body: some View {
        HStack(spacing: 8) {
            Image(systemName: "magnifyingglass").foregroundStyle(palette.muted)
            TextField(hint, text: $text, prompt: Text(hint).foregroundStyle(palette.muted)).foregroundStyle(palette.text).submitLabel(.search).autocorrectionDisabled()
                .focused($isTyping)
            if !text.isEmpty {
                Button(T.common.clear, systemImage: "xmark.circle.fill") { text = "" }.labelStyle(.iconOnly).buttonStyle(LargeTapTargetStyle()).foregroundStyle(palette.muted).padding(.trailing, -14)
            }
        }
        .padding(.horizontal, 14)
        .frame(minHeight: 44)
        .background(palette.fill, in: .capsule)
        .contentShape(.capsule).onTapGesture { isTyping = true }
        .padding(.horizontal, Sizes.margin)
    }
}

extension View {
    /// The system's field, below the bar. It can be left out while there is nothing to search.
    @ViewBuilder func searchable(_ text: Binding<String>, prompt: String, isShown: Bool) -> some View {
        if isShown { searchable(text: text, placement: .navigationBarDrawer(displayMode: .always), prompt: prompt) } else { self }
    }
}

/// A choice in a list of settings. Where its value finds no place next to the name, it goes below. The system's own picker sets it in there.
struct ChoiceRow<Value: Hashable, Label: View>: View {
    let value: Value
    let options: [(Value, String)]
    let name: String
    let change: (Value) -> Void
    @ViewBuilder let label: Label
    @Environment(\.isEnabled) private var isEnabled
    @Environment(\.palette) private var palette

    var body: some View {
        ViewThatFits(in: .horizontal) {
            HStack(spacing: Sizes.gap) {
                label.lineLimit(1)
                Spacer(minLength: 0)
                menu.lineLimit(1)
            }
            VStack(alignment: .leading, spacing: Sizes.lines) {
                label
                menu
            }
        }
        .accessibilityElement(children: .combine)
    }

    private var menu: some View {
        Menu {
            Picker(name, selection: Binding(get: { value }, set: change)) { ForEach(options, id: \.0) { Text($0.1).tag($0.0) } }.pickerStyle(.inline).labelsHidden()
        } label: {
            HStack(spacing: 5) {
                Text(options.first { $0.0 == value }?.1 ?? "").multilineTextAlignment(.leading)
                Image(systemName: "chevron.up.chevron.down").font(.caption2.weight(.semibold))
            }
            .foregroundStyle(palette.muted.opacity(isEnabled ? 1 : 0.5)).contentShape(.rect)
        }
    }
}

/// One of a few, in the style's way.
struct ChoiceBar: View {
    let choices: [Choice]
    let look: SelectorLook
    /// Parts of a page rather than what one section shows.
    var isLarge = false
    /// All share the whole width.
    var isFull = false
    @Binding var selected: String
    @Environment(\.palette) private var palette

    var body: some View {
        switch look {
        case .slider:
            row { option, on in
                text(option, on ? palette.onSelected : palette.muted, isLarge ? 14 : 11)
                    .background { if on { palette.control.fill(palette.selected) } }
                    .overlay { if on, palette.style.isTinted { palette.control.stroke(palette.primary.opacity(0.4), lineWidth: 1) } }
            }
            .padding(2)
            .background(palette.fill.opacity(0.6), in: palette.control)
        case .joined:
            let shape = palette.control
            row { option, on in
                text(option, on ? palette.text : palette.muted, 12)
                    .background(on ? palette.primary.opacity(0.3) : .clear)
                    .overlay(alignment: .leading) { if option.id != choices.first?.id { Rectangle().fill(palette.border).frame(width: 1) } }
            }
            .background(palette.card)
            .clipShape(shape)
            .overlay { shape.stroke(palette.border, lineWidth: 1) }
        case .underline:
            row { option, on in
                text(option, on ? palette.text : palette.muted, isLarge ? 14 : 9)
                    .background(isLarge && on ? palette.primary.opacity(0.14) : .clear)
                    .overlay(alignment: .bottom) { if on { Rectangle().fill(palette.primary).frame(height: 2) } }
            }
            .background(alignment: .bottom) { if isLarge { Rectangle().fill(palette.border).frame(height: 1) } }
        case .folder:
            row { option, on in
                text(option, on ? palette.text : palette.muted, isLarge ? 16 : 12).background(on ? palette.background : .clear)
            }
            .background(palette.card)
        }
    }

    private func row(@ViewBuilder _ cell: @escaping (Choice, Bool) -> some View) -> some View {
        HStack(spacing: 0) {
            ForEach(choices, id: \.id) { option in
                let on = selected == option.id
                Button { selected = option.id } label: { cell(option, on).expandHitArea(isLarge ? 44 : isFull ? 36 : 30) }
                    .buttonStyle(.plain)
                    .accessibilityAddTraits(on ? .isSelected : [])
            }
        }
    }
    private func text(_ option: Choice, _ color: Color, _ padding: CGFloat) -> some View {
        Text(option.title).font((isLarge ? Font.subheadline : .footnote).weight(.semibold)).lineLimit(1).fixedSize()
            .foregroundStyle(color).padding(.horizontal, padding).frame(maxWidth: isFull ? .infinity : nil, minHeight: isLarge ? 44 : isFull ? 36 : 30)
    }
}
