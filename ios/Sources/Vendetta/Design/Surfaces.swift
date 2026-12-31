import SwiftUI
import VendettaCore

extension View {
    /// Filters, menus and tags, all of one size.
    func chip(on: Bool = false, palette: Palette) -> some View {
        font(.footnote.weight(.semibold))
            .lineLimit(1)
            .padding(.horizontal, 12)
            .frame(minHeight: Sizes.chip)
            .foregroundStyle(on ? palette.onSelected : palette.text)
            .background(on ? palette.selected : palette.style.isOutlined ? palette.card : palette.fill.opacity(0.6), in: palette.control)
            .overlay { if on ? palette.style.isTinted : palette.style.isOutlined { palette.control.stroke(on ? palette.mark.opacity(0.4) : palette.border, lineWidth: 1) } }
            .expandHitArea(Sizes.chip)
    }

    /// Every other row, in styles that have no lines between them.
    @ViewBuilder func striped(_ index: Int, _ palette: Palette) -> some View {
        if palette.style.isStriped { background(index.isMultiple(of: 2) ? .clear : palette.card) } else { self }
    }

    /// A row of a `List` that looks like the rows of pages. Lists are for what can be swiped away.
    func pageRow(_ index: Int = 0, _ palette: Palette) -> some View {
        listRowInsets(Sizes.rowPadding).listRowSeparatorTint(palette.separator)
            .listRowSeparator(palette.style.isStriped ? .hidden : .automatic).listRowSeparator(.hidden, edges: .top)
            .listRowBackground(palette.style.isStriped && !index.isMultiple(of: 2) ? palette.card : .clear)
    }
    /// Something between those rows, with room of its own.
    func pagePart(top: CGFloat = 0, bottom: CGFloat = 0) -> some View {
        listRowInsets(EdgeInsets(top: top, leading: 0, bottom: bottom, trailing: 0)).listRowSeparator(.hidden).listRowBackground(Color.clear)
    }
    func pageList() -> some View { listStyle(.plain).environment(\.defaultMinListRowHeight, 1) }

    /// A box around things that belong together.
    @ViewBuilder
    func panel(_ palette: Palette, tint: Color? = nil) -> some View {
        switch palette.style.panel {
        case .filled: background((tint?.opacity(0.14)).map(AnyShapeStyle.init) ?? AnyShapeStyle(palette.card), in: palette.panel)
        case .outlined: background(palette.card, in: palette.panel).background(tint?.opacity(0.2) ?? .clear, in: palette.panel).overlay { palette.panel.strokeBorder(tint?.opacity(0.7) ?? palette.border, lineWidth: 1) }
        case .plain: if let tint { background(tint.opacity(0.14), in: palette.panel) } else { self }
        }
    }

    /// Liquid Glass where it exists, a tinted capsule before that. Square buttons are plain boxes.
    /// `isOverPage` is for white text over a page, as with `pillOverPage`.
    @ViewBuilder
    func pill(prominent: Bool, palette: Palette, isOverPage: Bool = false) -> some View {
        if palette.style.controls == .square {
            background(prominent ? palette.primary : palette.fill, in: palette.control)
                .overlay { if palette.style.isOutlined, !prominent { palette.control.stroke(palette.border, lineWidth: 1) } }
        } else if #available(iOS 26, *) {
            glassEffect(prominent ? .regular.tint(palette.primary).interactive() : .regular.tint(isOverPage ? .black.opacity(0.5) : nil).interactive(), in: .capsule)
        } else {
            background(prominent ? AnyShapeStyle(palette.primary) : isOverPage ? AnyShapeStyle(.black.opacity(0.55)) : AnyShapeStyle(palette.fill), in: .capsule)
        }
    }

    /// For white controls over the pages of a chapter. Many pages are white, on which clear glass can't be read.
    @ViewBuilder
    func pillOverPage(isInteractive: Bool = true) -> some View {
        if #available(iOS 26, *) {
            glassEffect(.regular.tint(.black.opacity(0.5)).interactive(isInteractive), in: .capsule)
        } else {
            background(.black.opacity(0.55), in: .capsule)
        }
    }

    /// For what opens over a page or a list. Glass is for buttons and bars; text on it is hard to read here.
    // parity: app.solid-sheets
    func opaqueSheet(_ heights: Set<PresentationDetent> = [.medium, .large]) -> some View {
        environment(\.isInSheet, true).presentationDetents(heights).modifier(SheetColor())
            // Scrolling first makes the sheet as tall as it gets.
            .presentationContentInteraction(.resizes)
            .modifier(HorizontalBar())
    }

    /// Something that stays below the title bar. The page fades out under both, or ends there on older systems.
    @ViewBuilder
    func topBar(@ViewBuilder _ content: () -> some View) -> some View {
        if #available(iOS 26, *) { safeAreaBar(edge: .top, spacing: 0, content: content) } else { safeAreaInset(edge: .top, spacing: 0) { content().modifier(PageColor()) } }
    }

    @ViewBuilder
    func themedBackground(_ palette: Palette) -> some View {
        let view = scrollContentBackground(.hidden).background {
            palette.background
                .overlay(alignment: .top) {
                    if palette.style.hasGlow, !UIAccessibility.isReduceTransparencyEnabled {
                        LinearGradient(colors: [palette.primary.opacity(palette.background.isBright ? 0.12 : 0.22), .clear], startPoint: .top, endPoint: .bottom).frame(height: 300)
                    }
                }
                .ignoresSafeArea()
        }
        if #available(iOS 26, *) {
            // Covers are busy; a hard edge under the title looks like a separate bar.
            view.scrollEdgeEffectStyle(.soft, for: .top)
        } else {
            view
        }
    }
}

private struct PageColor: ViewModifier {
    @Environment(\.palette) private var palette
    func body(content: Content) -> some View { content.background(palette.background) }
}
private struct SheetColor: ViewModifier {
    @Environment(\.palette) private var palette
    func body(content: Content) -> some View { content.presentationBackground(palette.background).withLessMotion() }
}

/// Where the system stacks buttons in a column, it would keep room for one beside the rows, although these sheets have buttons with words, which stay above.
/// In landscape that room is needed: the camera is at the bottom then, over the rows.
private struct HorizontalBar: ViewModifier {
    @Environment(\.verticalSizeClass) private var height
    func body(content: Content) -> some View {
        if #available(iOS 27.1, *) { content.toolbarVerticalBehavior(height == .compact ? .automatic : .disabled) } else { content }
    }
}

extension View {
    /// Whatever would unfold or move is there at once while the system reduces motion.
    // parity: app.reduced-motion
    func withLessMotion() -> some View { modifier(LessMotion()) }
}

private struct LessMotion: ViewModifier {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    func body(content: Content) -> some View { content.transaction { if reduceMotion { $0.animation = nil } } }
}

// parity: app.vibrations
extension View {
    /// A light tap when `trigger` changes, unless vibrations are off.
    func selectionFeedback(_ trigger: some Equatable) -> some View {
        sensoryFeedback(trigger: trigger) { _, _ in AppSettings.shared.vibrates ? .selection : nil }
    }
}
