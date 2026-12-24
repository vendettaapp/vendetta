import SwiftUI
import VendettaCore

/// Which buttons stand at the bottom of the reader, and in what order.
// parity: reader.buttons
struct ReaderButtonsScreen: View {
    @State private var shown: [ReaderButton] = []
    @State private var error: CoreError?
    @Environment(AppModel.self) private var app
    private static let most = 5

    var body: some View {
        let hidden = ReaderButton.allCases.filter { !shown.contains($0) }
        ThemedList {
            SwiftUI.Section {
                ForEach(shown, id: \.self) { row($0) }
                    .onMove { from, to in
                        var new = shown
                        new.move(fromOffsets: from, toOffset: to)
                        set(new)
                    }
                    .onDelete { gone in set(shown.enumerated().filter { !gone.contains($0.offset) }.map(\.element)) }
            } header: { Text(T.readerButton.atTheBottom) } footer: {
                Text(shown.count == Self.most ? T.readerButton.room(Self.most) : T.readerButton.whatIsntHereIsIn)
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
                        .disabled(shown.count == Self.most)
                        .accessibilityLabel(T.common.addNamed(name: Texts.said(button.label())))
                    }
                }
            }
            SwiftUI.Section { Button(T.readerButton.resetReaderButtons, role: .destructive) { set(nil) } }
        }
        .environment(\.editMode, .constant(.active))
        // Rows that come in later don't get their handles otherwise.
        .id(shown.count)
        .navigationTitle(T.readerButton.readerButtons)
        .navigationBarTitleDisplayMode(.inline)
        .alert(for: $error)
        .onAppear(perform: load)
    }

    private func row(_ button: ReaderButton) -> some View { Label(Texts.said(button.label()), systemImage: button.symbol()) }
    private func load() { shown = (try? app.core.readerButtons()) ?? [] }
    private func set(_ new: [ReaderButton]?) {
        do { try app.core.setReaderButtons(shown: new) } catch { self.error = error.core }
        load()
        ReaderSettings.shared.reload()
    }
}
