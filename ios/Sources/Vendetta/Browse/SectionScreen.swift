import SwiftUI
import VendettaCore

/// How a section looks and the code that makes it, or the code for a new one.
// parity: page.code
struct SectionScreen: View {
    let tracker: Tracker
    let ref: PageRef
    /// Nil for a new one.
    let part: EditableSection?
    let done: () -> Void
    @State private var style: String?
    @State private var text = ""
    @State private var savedCode = ""
    @State private var isBusy = false
    @FocusState private var isWriting: Bool
    @State private var error: CoreError?
    @Environment(AppModel.self) private var app

    init(tracker: Tracker, ref: PageRef, part: EditableSection?, done: @escaping () -> Void) {
        (self.tracker, self.ref, self.part, self.done) = (tracker, ref, part, done)
        _style = State(initialValue: part?.style)
    }

    private static let codeExample = """
    {
      "sections": [
        {
          "id": "hello",
          "title": "Hello",
          "component": {
            "type": "text",
            "layout": "box",
            "icon": "sparkles",
            "text": "This came from code."
          }
        }
      ]
    }
    """

    var body: some View {
        ThemedForm {
            SwiftUI.Section {
                Picker(T.pageEditor.style, selection: $style) {
                    Text(T.pageEditor.sameAsThePage).tag(String?.none)
                    ForEach(styles(), id: \.id) { Text($0.name).tag(String?.some($0.id)) }
                }
            }
            SwiftUI.Section {
                TextEditor(text: $text).font(.footnote.monospaced()).frame(height: 320).autocorrectionDisabled().textInputAutocapitalization(.never)
                    // The other keyboards turn quotes into curly ones.
                    .keyboardType(.asciiCapable)
                    .focused($isWriting)
                    .accessibilityLabel(T.pageEditor.code)
            } header: { Text(T.pageEditor.code).muted() } footer: { Text(T.pageEditor.codeExplained).muted() }
            SwiftUI.Section {
                if text.isEmpty {
                    Button(T.pageEditor.startWithAnExample) { text = Self.codeExample }
                    PasteButton(payloadType: String.self) { text = $0.first ?? text }.labelStyle(.titleAndIcon)
                } else {
                    Button(T.common.copy) { UIPasteboard.general.string = text }
                }
                if part != nil { Button(T.pageEditor.addAsANewSection) { save(asNew: true) }.disabled(text.isEmpty || isBusy) }
            }
            if let part, part.hasCustomCode, part.canReset {
                SwiftUI.Section {
                    Button(T.pageEditor.backToTheOriginal, role: .destructive) {
                        do {
                            try app.core.resetSectionCode(tracker: tracker.id, page: ref, section: part.id)
                            app.pageChanged()
                            done()
                        } catch { self.error = error.core }
                    }
                }
            }
        }
        .navigationTitle(part?.title ?? T.pageEditor.fromCode2)
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            if part != nil { ToolbarItem(placement: .cancellationAction) { Button(T.common.cancel, action: done) } }
            ToolbarItem(placement: .confirmationAction) {
                if isBusy { ProgressView() } else {
                    Button(part == nil ? T.common.add : T.common.save) { save(asNew: part == nil) }.disabled(text.isEmpty || (text == savedCode && style == part?.style))
                }
            }
        }
        .interactiveDismissDisabled(text != savedCode)
        .alert(for: $error)
        .onAppear {
            guard let part, savedCode.isEmpty else { return }
            savedCode = app.core.logErrors { try $0.sectionCode(tracker: tracker.id, page: ref, section: part.id) } ?? ""
            text = savedCode
        }
    }

    private func save(asNew: Bool) {
        isWriting = false
        Task {
            isBusy = true
            defer { isBusy = false }
            do {
                var ids = asNew ? [] : part.map { [$0.id] } ?? []
                if asNew || text != savedCode { ids = try await app.core.setSectionCode(tracker: tracker.id, page: ref, section: asNew ? nil : part?.id, text: text) }
                for id in ids { try app.core.setSectionStyle(tracker: tracker.id, page: ref, section: id, style: style) }
                app.pageChanged()
                done()
            } catch { self.error = error.core }
        }
    }
}
