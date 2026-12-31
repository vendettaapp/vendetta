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
        ChoiceRowLayout(gap: Sizes.gap, lines: Sizes.lines) {
            label
            menu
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

/// The name and the value on one line, or the value below the name. Not `ViewThatFits`: asked for its ideal width, a `Label` in a list says only that of
/// its icon, so that both seemed to fit and were cut off.
private struct ChoiceRowLayout: Layout {
    let gap: CGFloat
    /// Between the name and a value below it.
    let lines: CGFloat

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let (name, value, isBelow) = sizes(proposal.width, subviews)
        if isBelow { return CGSize(width: proposal.width ?? max(name.width, value.width), height: name.height + lines + value.height) }
        return CGSize(width: proposal.width ?? (name.width + gap + value.width), height: max(name.height, value.height))
    }
    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        let (name, value, isBelow) = sizes(bounds.width, subviews)
        if isBelow {
            subviews[0].place(at: bounds.origin, proposal: ProposedViewSize(width: bounds.width, height: name.height))
            subviews[1].place(at: CGPoint(x: bounds.minX, y: bounds.minY + name.height + lines), proposal: ProposedViewSize(width: bounds.width, height: value.height))
        } else {
            subviews[0].place(at: CGPoint(x: bounds.minX, y: bounds.midY), anchor: .leading, proposal: ProposedViewSize(width: bounds.width - gap - value.width, height: name.height))
            subviews[1].place(at: CGPoint(x: bounds.maxX, y: bounds.midY), anchor: .trailing, proposal: ProposedViewSize(value))
        }
    }

    private func sizes(_ width: CGFloat?, _ subviews: Subviews) -> (name: CGSize, value: CGSize, isBelow: Bool) {
        let all = ProposedViewSize(width: width ?? .infinity, height: nil)
        let (name, value) = (subviews[0].sizeThatFits(all), subviews[1].sizeThatFits(all))
        return (name, value, name.width + gap + value.width > (width ?? .infinity))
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
                    .overlay { if on, palette.style.isTinted { palette.control.stroke(palette.mark.opacity(0.4), lineWidth: 1) } }
            }
            .padding(2)
            .background(palette.fill.opacity(0.6), in: palette.control)
        case .joined:
            let shape = palette.control
            row { option, on in
                text(option, on ? palette.text : palette.muted, 12)
                    .background(on ? palette.mark.opacity(0.3) : .clear)
                    .overlay(alignment: .leading) { if option.id != choices.first?.id { Rectangle().fill(palette.border).frame(width: 1) } }
            }
            .background(palette.card)
            .clipShape(shape)
            .overlay { shape.stroke(palette.border, lineWidth: 1) }
        case .underline:
            row { option, on in
                text(option, on ? palette.text : palette.muted, isLarge ? 14 : 9)
                    .background(isLarge && on ? palette.mark.opacity(0.14) : .clear)
                    .overlay(alignment: .bottom) { if on { Rectangle().fill(palette.mark).frame(height: 2) } }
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
