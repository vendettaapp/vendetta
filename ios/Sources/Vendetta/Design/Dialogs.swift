import SwiftUI
import VendettaCore

extension View {
    /// Asks for one name.
    func naming(_ title: String, isPresented: Binding<Bool>, name: Binding<String>, done: @escaping (String) -> Void) -> some View {
        alert(title, isPresented: isPresented) {
            TextField(T.categories.name, text: name)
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
        alert(error.wrappedValue?.title ?? "", isPresented: Binding(get: { error.wrappedValue != nil }, set: { if !$0 { error.wrappedValue = nil } })) {
        } message: {
            Text(error.wrappedValue?.detail ?? "")
        }
    }
}

extension View {
    /// Asks before something is gone for good.
    func asking<Item>(_ item: Binding<Item?>, _ title: (Item) -> String, message: String? = nil, button: String, action: @escaping (Item) -> Void) -> some View {
        confirmationDialog(item.wrappedValue.map(title) ?? "", isPresented: Binding(get: { item.wrappedValue != nil }, set: { if !$0 { item.wrappedValue = nil } }),
                           titleVisibility: .visible, presenting: item.wrappedValue) { item in
            Button(button, role: .destructive) { action(item) }
        } message: { _ in if let message { Text(message) } }
    }
}
