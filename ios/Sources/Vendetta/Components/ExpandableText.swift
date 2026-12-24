import SwiftUI
import VendettaCore

struct ExpandableText: View {
    let text: String
    var limit = 5
    @State private var expanded = false
    /// What would give something away.
    @State private var shown = false
    @State private var fullHeight: CGFloat = 0
    @State private var shortHeight: CGFloat = 0
    @Environment(\.palette) private var palette

    var body: some View {
        // Reading its marks once is enough for both.
        let content = content
        VStack(alignment: .leading, spacing: 6) {
            content.lineLimit(expanded ? nil : limit)
                .background { measure($shortHeight) }
                .background {
                    content.fixedSize(horizontal: false, vertical: true).hidden().background { measure($fullHeight) }
                }
            if fullHeight > shortHeight + 1 || expanded {
                Button(expanded ? T.series.showLess : T.series.showMore) { withAnimation(.snappy) { expanded.toggle() } }
                    .font(.subheadline.weight(.semibold))
                    .foregroundStyle(palette.link)
            }
        }
        .padding(.horizontal, Sizes.margin)
    }

    @ViewBuilder private var content: some View {
        let spoils = text.contains("||")
        let view = Text(styled(spoils)).font(.subheadline).foregroundStyle(palette.text).lineSpacing(3)
            .frame(maxWidth: .infinity, alignment: .leading)
        if spoils, !shown {
            view.contentShape(.rect).onTapGesture { withAnimation(.snappy) { shown = true } }
                .accessibilityLabel(Spoilers.hidden(text)).accessibilityHint(T.series.showsTheSpoiler).accessibilityAddTraits(.isButton)
        } else {
            view
        }
    }

    // parity: page.spoilers
    private func styled(_ spoils: Bool) -> AttributedString {
        guard spoils else { return Spoilers.styled(text) }
        return textParts(text: text).reduce(into: AttributedString()) { all, part in
            var piece = Spoilers.styled(part.text)
            if part.isSpoiler {
                piece.backgroundColor = palette.muted.opacity(shown ? 0.15 : 1)
                if !shown { piece.foregroundColor = .clear; piece.link = nil }
            }
            all += piece
        }
    }

    private func measure(_ height: Binding<CGFloat>) -> some View {
        GeometryReader { g in
            Color.clear.onAppear { height.wrappedValue = g.size.height }
                .onChange(of: g.size.height) { height.wrappedValue = $1 }
        }
    }
}

enum Spoilers {
    /// For where there is no room to show them.
    static func hidden(_ text: String) -> String {
        text.contains("||") ? textParts(text: text).map { $0.isSpoiler ? T.series.spoiler : $0.text }.joined() : text
    }

    /// With what is bold or slanted in it.
    static func styled(_ text: String) -> AttributedString {
        (try? AttributedString(markdown: text, options: .init(interpretedSyntax: .inlineOnlyPreservingWhitespace))) ?? AttributedString(text)
    }

    /// For a few lines on something that opens.
    static func short(_ text: String) -> AttributedString {
        var all = styled(hidden(text))
        all.link = nil
        return all
    }
}
