import SwiftUI
import VendettaCore

/// A small drawing of what a choice does, inside the outline of a phone. The core says what is on it.
// parity: app.pictures
struct IllustrationView: View {
    let picture: VendettaCore.Illustration
    var height: CGFloat = 108
    var isChosen = false

    private var size: CGSize {
        // On its side it would be much wider than the others.
        picture.isWide ? CGSize(width: height * 0.82, height: height * 0.82 * 0.6) : CGSize(width: height * 0.6, height: height)
    }

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: height * 0.09, style: .continuous)
        IllustrationShapes(picture: picture)
            .frame(width: size.width, height: size.height)
            .background(picture.colors["background"].flatMap(Color.init(hex:)) ?? Color(.systemBackground))
            .clipShape(shape)
            .overlay { shape.strokeBorder(isChosen ? AnyShapeStyle(.tint) : AnyShapeStyle(.primary.opacity(0.35)), lineWidth: isChosen ? 2.5 : 1.5) }
    }
}

/// What is on it, without a phone around it.
struct IllustrationShapes: View {
    let picture: VendettaCore.Illustration
    @Environment(\.palette) private var palette

    var body: some View {
        Canvas { context, size in
            for mark in picture.shapes { draw(mark, in: size, context) }
        }
        .accessibilityHidden(true)
    }

    private func customColor(_ name: String) -> Color? { picture.colors[name].flatMap(Color.init(hex:)) }

    private func draw(_ mark: VendettaCore.IllustrationShape, in size: CGSize, _ context: GraphicsContext) {
        switch mark {
        case .block(let x, let y, let width, let height, let radius, let tone):
            let rect = CGRect(x: x * size.width, y: y * size.height, width: width * size.width, height: height * size.height)
            context.fill(Path(roundedRect: rect, cornerRadius: radius * size.width, style: .continuous), with: .color(color(tone)))
        case .arrow(let x, let y, let heading):
            let name = switch heading {
            case .left: "arrow.left"
            case .right: "arrow.right"
            case .up: "arrow.up"
            case .down: "arrow.down"
            }
            write(Text(Image(systemName: name)), x, y, size, context, color: customColor("primary") ?? palette.link)
        case .label(let x, let y, let text): write(Text(text), x, y, size, context, color: customColor("text") ?? .primary)
        }
    }
    private func write(_ text: Text, _ x: Double, _ y: Double, _ size: CGSize, _ context: GraphicsContext, color: Color) {
        let text = text.font(.system(size: min(size.width, size.height) * 0.21, weight: .bold, design: .rounded)).foregroundStyle(color)
        context.draw(text, at: CGPoint(x: x * size.width, y: y * size.height))
    }
    private func color(_ tone: IllustrationColor) -> Color {
        switch tone {
        case .page: customColor("card") ?? Color(.systemGray3)
        case .muted: customColor("mutedText")?.opacity(0.6) ?? Color(.systemGray5)
        case .accent: customColor("primary") ?? palette.link
        case .text: customColor("text") ?? .primary
        // Not green, which many users can't tell from orange.
        case .forward: .blue.opacity(0.55)
        case .back: .orange.opacity(0.55)
        }
    }
}

/// Choices next to each other, each with its drawing.
struct IllustrationPicker: View {
    let value: String
    let options: [FormOption]
    let pick: (String) -> Void

    /// The same for all, or the drawings would stand at different heights. "Automatic (Right to Left)" needs three in some languages.
    private var lines: Int {
        let longest = options.map(\.label.count).max() ?? 0
        return longest > 25 ? 3 : longest > 14 ? 2 : 1
    }

    var body: some View {
        ScrollViewReader { proxy in
            Sideways(margin: 20) {
                HStack(alignment: .bottom, spacing: 14) {
                    ForEach(options, id: \.value) { option in card(option).id(option.value) }
                }
            }
            // To the edges of its row, as there may be more than fit.
            .padding(.horizontal, -20)
            .onAppear { proxy.scrollTo(value, anchor: .center) }
        }
    }

    private func card(_ option: FormOption) -> some View {
        let isChosen = option.value == value
        return Button { pick(option.value) } label: {
            VStack(spacing: 7) {
                if let picture = option.illustration { IllustrationView(picture: picture, isChosen: isChosen) }
                Text(option.label).font(.caption).multilineTextAlignment(.center).lineLimit(lines, reservesSpace: true)
                Image(systemName: isChosen ? "checkmark.circle.fill" : "circle").font(.title3).foregroundStyle(isChosen ? AnyShapeStyle(.tint) : AnyShapeStyle(.tertiary))
            }
            .frame(width: 92)
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(option.label)
        .accessibilityAddTraits(isChosen ? [.isButton, .isSelected] : .isButton)
    }
}
