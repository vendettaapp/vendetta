import SwiftUI
import VendettaCore

/// Lets the user pick and order the buttons at the bottom of the reader.
// parity: reader.buttons
struct ReaderButtonsScreen: View {
    @State private var shown: [ReaderButton] = []
    @State private var error: CoreError?
    @State private var isResetting = false
    @Environment(AppModel.self) private var app
    private static let maxCount = 5

    var body: some View {
        let hidden = ReaderButton.allCases.filter { !shown.contains($0) }
        ThemedList {
            SwiftUI.Section {
                ForEach(shown, id: \.self) { row($0) }
                    .onMove { from, to in
                        var buttons = shown
                        buttons.move(fromOffsets: from, toOffset: to)
                        set(buttons)
                    }
                    .onDelete { deleted in set(shown.enumerated().filter { !deleted.contains($0.offset) }.map(\.element)) }
            } header: { Text(T.readerButton.atTheBottom) } footer: {
                Text(shown.count == Self.maxCount ? T.readerButton.room(Self.maxCount) : T.readerButton.whatIsntHereIsIn)
            }
            if !hidden.isEmpty {
                SwiftUI.Section(T.readerButton.inTheMenu) {
                    ForEach(hidden, id: \.self) { button in
                        Button { set(shown + [button]) } label: {
                            HStack(spacing: 14) {
                                Image(systemName: "plus.circle.fill").symbolRenderingMode(.multicolor).font(.title3)
                                row(button)
                            }
                        }
                        .foregroundStyle(.primary)
                        .disabled(shown.count == Self.maxCount)
                        .accessibilityLabel(T.common.addNamed(name: Texts.observed(button.label())))
                    }
                }
            }
            SwiftUI.Section {
                Button(T.readerButton.resetReaderButtons, role: .destructive) { isResetting = true }
                    .confirmationDialog(T.readerButton.resetReaderButtons, isPresented: $isResetting, titleVisibility: .visible) { Button(T.common.reset, role: .destructive) { set(nil) } }
            }
        }
        .environment(\.editMode, .constant(.active))
        // Otherwise rows that are added later have no drag handles.
        .id(shown.count)
        .navigationTitle(T.readerButton.readerButtons)
        .navigationBarTitleDisplayMode(.inline)
        .alert(for: $error)
        .onAppear(perform: load)
    }

    private func row(_ button: ReaderButton) -> some View { Label(Texts.observed(button.label()), systemImage: button.symbol()) }
    private func load() { shown = app.core.logErrors { try $0.readerButtons() } ?? [] }
    private func set(_ buttons: [ReaderButton]?) {
        do { try app.core.setReaderButtons(shown: buttons) } catch { self.error = error.core }
        load()
        ReaderSettings.shared.reload()
    }
}
