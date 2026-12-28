import SwiftUI
import VendettaCore

/// Says what was just done, and takes it back. Goes away by itself.
// parity: app.undo
struct UndoBar: ViewModifier {
    /// Above what is at the bottom of the screen.
    let bottom: CGFloat
    @Environment(AppModel.self) private var app
    @Environment(\.palette) private var palette

    func body(content: Content) -> some View {
        content.overlay(alignment: .bottom) {
            if let step = app.pendingUndo {
                HStack(spacing: 14) {
                    Text(step.label()).lineLimit(3).foregroundStyle(palette.text)
                    Button { withAnimation(.snappy) { app.undoLastChange() } } label: { Text(T.undo.undo).fontWeight(.semibold).frame(minWidth: 44, minHeight: 44).contentShape(.rect) }.foregroundStyle(palette.link)
                }
                .font(.subheadline)
                .buttonStyle(.plain)
                .padding(.horizontal, 20).padding(.vertical, 2).frame(minHeight: 48)
                .modifier(UndoBackground())
                .padding(.horizontal, Sizes.margin).padding(.bottom, bottom)
                .transition(.move(edge: .bottom).combined(with: .opacity))
                // Its words were announced when it came.
                .accessibilityElement(children: .contain)
            }
        }
        .animation(.snappy, value: app.pendingUndo.map(ObjectIdentifier.init))
    }
}

/// Over a `TabView`, iOS 26 hands touches on to the page behind, except on glass that is interactive. So the plain boxes have it below them, too.
private struct UndoBackground: ViewModifier {
    @Environment(\.palette) private var palette

    func body(content: Content) -> some View {
        if #available(iOS 26, *), palette.style.controls == .square {
            content.pill(prominent: false, palette: palette).glassEffect(.regular.interactive(), in: palette.control)
        } else {
            content.pill(prominent: false, palette: palette)
        }
    }
}
