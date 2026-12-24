import SwiftUI
import VendettaCore

/// For pages that move by themselves: there for a moment, and for as long as they are held.
struct AutomaticBar: View {
    let model: ReaderModel
    @State private var isShown = true

    var body: some View {
        let options = model.options
        Group {
            if isShown || model.isHeld || UIAccessibility.isVoiceOverRunning {
                HStack(spacing: 4) {
                    button(T.reader.slower, "minus") { model.changeSpeed(-1) }
                    Text(model.mode.isStrip() ? "\(Int((options.scrollSpeed / 80 * 100).rounded()))%" : "\(Int(options.pageSeconds)) s")
                        .font(.footnote.weight(.semibold).monospacedDigit()).frame(minWidth: 44)
                    button(T.reader.faster, "plus") { model.changeSpeed(1) }
                    button(model.isHeld ? T.reader.goOn : T.reader.pause, model.isHeld ? "play.fill" : "pause.fill") { model.isHeld.toggle() }
                    button(T.reader.stop, "xmark") { model.isAutomatic = false }
                }
                .padding(.horizontal, 6)
                .pillOverPage()
                .transition(.opacity)
            }
        }
        .foregroundStyle(.white)
        .environment(\.colorScheme, .dark)
        .frame(maxHeight: .infinity, alignment: .bottom)
        .padding(.bottom, 24)
        .animation(.easeInOut(duration: 0.2), value: isShown || model.isHeld)
        .task(id: model.touched) {
            isShown = true
            try? await Task.sleep(for: .seconds(3))
            if !Task.isCancelled { isShown = false }
        }
    }

    private func button(_ name: String, _ symbol: String, _ action: @escaping () -> Void) -> some View {
        Button(action: action) { Image(systemName: symbol).font(.body.weight(.semibold)).frame(width: 44, height: 44).contentShape(.rect) }
            .buttonStyle(.plain).accessibilityLabel(name)
    }
}
