import NaturalLanguage
import SwiftUI
import Translation
import VendettaCore

struct ExpandableText: View {
    let text: String
    var limit = 5
    @State private var expanded = false
    /// What would give something away.
    @State private var shown = false
    @State private var fullHeight: CGFloat = 0
    @State private var shortHeight: CGFloat = 0
    @State private var canTranslate = false
    @State private var isTranslating = false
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
            let isCut = fullHeight > shortHeight + 1 || expanded
            if isCut || canTranslate {
                HStack(spacing: 20) {
                    if isCut { button(expanded ? T.series.showLess : T.series.showMore) { withAnimation(.snappy) { expanded.toggle() } } }
                    // parity: page.translate
                    if canTranslate { button(T.series.translate) { isTranslating = true } }
                }
            }
        }
        .task(id: text) { canTranslate = await Languages.isForeign(words) }
        .translationSheet(isPresented: $isTranslating, text: isTranslating ? words : "")
        .readable()
        .padding(.horizontal, Sizes.margin)
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    /// Without marks, and without spoilers that are still hidden.
    private var words: String {
        let parts = splitSpoilers(text: text).map { $0.isSpoiler && !shown ? T.series.spoiler : $0.text }
        return String(Spoilers.styled(parts.joined()).characters)
    }

    private func button(_ title: String, action: @escaping () -> Void) -> some View {
        Button(action: action) { Text(title).font(.subheadline.weight(.semibold)).foregroundStyle(palette.link).expandHitArea(20) }
            .buttonStyle(.plain)
    }

    @ViewBuilder private var content: some View {
        let hasSpoilers = text.contains("||")
        let view = Text(styled(hasSpoilers)).font(.subheadline).foregroundStyle(palette.text).lineSpacing(3)
            .frame(maxWidth: .infinity, alignment: .leading)
        if hasSpoilers, !shown {
            view.contentShape(.rect).onTapGesture { withAnimation(.snappy) { shown = true } }
                .accessibilityLabel(Spoilers.withHiddenSpoilers(text)).accessibilityHint(T.series.showsTheSpoiler).accessibilityAddTraits(.isButton)
        } else {
            view
        }
    }

    // parity: page.spoilers
    private func styled(_ hasSpoilers: Bool) -> AttributedString {
        guard hasSpoilers else { return Spoilers.styled(text) }
        return splitSpoilers(text: text).reduce(into: AttributedString()) { all, part in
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

private enum Languages {
    /// Whether a text is clearly in a language that isn't among those of the device.
    static func isForeign(_ text: String) async -> Bool {
        guard #available(iOS 17.4, *), text.count >= 20 else { return false }
        let recognizer = NLLanguageRecognizer()
        recognizer.processString(text)
        guard let (language, certainty) = recognizer.languageHypotheses(withMaximum: 1).first, certainty > 0.8 else { return false }
        let code = Locale.Language(identifier: language.rawValue).languageCode
        return !Locale.preferredLanguages.contains { Locale.Language(identifier: $0).languageCode == code }
    }
}

private extension View {
    @ViewBuilder func translationSheet(isPresented: Binding<Bool>, text: String) -> some View {
        if #available(iOS 17.4, *) { translationPresentation(isPresented: isPresented, text: text) } else { self }
    }
}

enum Spoilers {
    /// For where there is no room to show them.
    static func withHiddenSpoilers(_ text: String) -> String {
        text.contains("||") ? splitSpoilers(text: text).map { $0.isSpoiler ? T.series.spoiler : $0.text }.joined() : text
    }

    /// With what is bold or slanted in it.
    static func styled(_ text: String) -> AttributedString {
        (try? AttributedString(markdown: text, options: .init(interpretedSyntax: .inlineOnlyPreservingWhitespace))) ?? AttributedString(text)
    }

    /// For a few lines on something that opens.
    static func short(_ text: String) -> AttributedString {
        var all = styled(withHiddenSpoilers(text))
        all.link = nil
        return all
    }
}
