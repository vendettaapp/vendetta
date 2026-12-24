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
            if let step = app.undoable {
                HStack(spacing: 14) {
                    Text(step.label()).lineLimit(1).minimumScaleFactor(0.8).foregroundStyle(palette.text)
                    Button(T.undo.undo) { withAnimation(.snappy) { app.takeBack() } }.fontWeight(.semibold).foregroundStyle(palette.link)
                }
                .font(.subheadline)
                .buttonStyle(.plain)
                .padding(.horizontal, 20).frame(minHeight: 48)
                .pill(prominent: false, palette: palette)
                .padding(.horizontal, Sizes.margin).padding(.bottom, bottom)
                .transition(.move(edge: .bottom).combined(with: .opacity))
                .accessibilityAddTraits(.isStaticText)
            }
        }
        .animation(.snappy, value: app.undoable.map(ObjectIdentifier.init))
    }
}
