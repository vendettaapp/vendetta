import SwiftUI
import VendettaCore

extension View {
    /// Asks for one name.
    func namePrompt(_ title: String, isPresented: Binding<Bool>, name: Binding<String>, placeholder: String = T.categories.name, keyboard: UIKeyboardType = .default, done: @escaping (String) -> Void) -> some View {
        alert(title, isPresented: isPresented) {
            TextField(placeholder, text: name).keyboardType(keyboard)
            Button(T.common.save) {
                let entered = name.wrappedValue.trimmingCharacters(in: .whitespacesAndNewlines)
                name.wrappedValue = ""
                if !entered.isEmpty { done(entered) }
            }
            Button(T.common.cancel, role: .cancel) { name.wrappedValue = "" }
        }
    }
}

extension View {
    func alert(for error: Binding<CoreError?>) -> some View {
        modifier(ErrorAlert(error: error))
    }
}

private struct ErrorAlert: ViewModifier {
    @Binding var error: CoreError?
    @State private var recoverySheet: AppSheet?

    func body(content: Content) -> some View {
        let said = error.map { describeError(error: $0) }
        content
            .alert(said?.title ?? "", isPresented: Binding(get: { error != nil }, set: { if !$0 { error = nil } }), presenting: said) { said in
                if let step = said.suggestedAction {
                    Button(step.label) {
                        // The question itself has to be gone.
                        Task {
                            try? await Task.sleep(for: .seconds(0.4))
                            recoverySheet = step.target.take()
                        }
                    }
                }
                Button(T.common.ok, role: .cancel) {}
            } message: { if !$0.text.isEmpty { Text($0.text) } }
            .onChange(of: error, initial: true) { if let error { error.logAlert() } }
            .sheet(item: $recoverySheet) { StartSheet(sheet: $0) }
    }
}

extension View {
    /// Asks before something is gone for good. An alert, as iOS 26 shows a `confirmationDialog` as a bubble that points at the view it belongs to, which is the whole page here.
    func confirmation<Item>(_ item: Binding<Item?>, _ title: (Item) -> String, message: String? = nil, button: String, action: @escaping (Item) -> Void) -> some View {
        alert(item.wrappedValue.map(title) ?? "", isPresented: Binding(get: { item.wrappedValue != nil }, set: { if !$0 { item.wrappedValue = nil } }), presenting: item.wrappedValue) { item in
            Button(button, role: .destructive) { action(item) }
            Button(T.common.cancel, role: .cancel) {}
        } message: { _ in if let message { Text(message) } }
    }
}
