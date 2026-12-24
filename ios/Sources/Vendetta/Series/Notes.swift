import SwiftUI

/// What someone wrote about a series, for themselves.
// parity: series.note
struct NoteBox: View {
    let note: String
    let edit: () -> Void
    @Environment(\.palette) private var palette

    var body: some View {
        Button(action: edit) {
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                Image(systemName: "note.text").foregroundStyle(palette.muted)
                Text(note).multilineTextAlignment(.leading).lineLimit(6).frame(maxWidth: .infinity, alignment: .leading)
            }
            .font(.subheadline)
            .padding(palette.inset(14))
            .panel(palette)
            .contentShape(palette.panel)
        }
        .buttonStyle(.plain)
        .foregroundStyle(palette.text)
        .padding(.horizontal, Sizes.margin)
        .accessibilityHint(T.notes.editsTheNote)
    }
}

struct NoteEditor: View {
    @Binding var note: String
    @State private var text: String
    @FocusState private var isFocused: Bool
    @Environment(\.dismiss) private var dismiss

    init(note: Binding<String>) {
        _note = note
        _text = State(initialValue: note.wrappedValue)
    }

    var body: some View {
        NavigationStack {
            ThemedForm {
                SwiftUI.Section {
                    TextField(T.notes.note, text: $text, axis: .vertical).lineLimit(6...).focused($isFocused)
                } footer: { Text(T.notes.onlyForYouItStays) }
                if !note.isEmpty { Button(T.notes.deleteNote, role: .destructive) { save("") } }
            }
            .navigationTitle(T.notes.note)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button(T.common.cancel) { dismiss() } }
                ToolbarItem(placement: .confirmationAction) { Button(T.common.done) { save(text) }.disabled(text == note) }
            }
        }
        .solidSheet()
        .interactiveDismissDisabled(text != note)
        .onAppear { isFocused = true }
    }

    private func save(_ new: String) {
        note = new.trimmingCharacters(in: .whitespacesAndNewlines)
        dismiss()
    }
}
