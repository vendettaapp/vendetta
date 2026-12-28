import SwiftUI
import VendettaCore

/// The buttons of automatic reading. They hide after a moment, unless it is paused.
struct AutomaticBar: View {
    let model: ReaderModel
    @State private var isShown = true

    var body: some View {
        let labels = model.options.speedButtonLabels(mode: model.mode)
        Group {
            if isShown || model.isAutomaticPaused || UIAccessibility.isVoiceOverRunning {
                HStack(spacing: 4) {
                    button(labels[0], "minus") { model.changeSpeed(raisesNumber: false) }
                    Text(model.options.speedText(mode: model.mode))
                        .font(.footnote.weight(.semibold).monospacedDigit()).frame(minWidth: 44)
                    button(labels[1], "plus") { model.changeSpeed(raisesNumber: true) }
                    button(model.isAutomaticPaused ? T.reader.goOn : T.reader.pause, model.isAutomaticPaused ? "play.fill" : "pause.fill") { model.isAutomaticPaused.toggle() }
                    button(T.reader.stop, "xmark") { model.isAutomatic = false }
                }
                .padding(.horizontal, 6)
                .pillOverPage()
                .transition(.opacity)
            }
        }
        .foregroundStyle(.white)
        .environment(\.colorScheme, .dark)
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .frame(maxHeight: .infinity, alignment: .bottom)
        .padding(.bottom, 24)
        .animation(.easeInOut(duration: 0.2), value: isShown || model.isAutomaticPaused)
        .task(id: model.lastAutomaticChange) {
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
