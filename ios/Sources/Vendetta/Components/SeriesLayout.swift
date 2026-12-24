import SwiftUI
import VendettaCore

/// Switches a screen between rows and covers.
struct LayoutPicker: View {
    @Binding var showsCovers: Bool

    var body: some View {
        Picker(T.lists.layout, selection: $showsCovers) {
            Label(T.lists.list, systemImage: "list.bullet").tag(false)
            Label(T.lists.covers, systemImage: "square.grid.2x2").tag(true)
        }
        .pickerStyle(.inline)
        if showsCovers { GridColumns().pickerStyle(.menu) }
    }
}

// parity: page.layout
struct LayoutMenu<More: View>: View {
    @Binding var showsCovers: Bool
    @ViewBuilder var more: More
    var body: some View {
        Menu {
            LayoutPicker(showsCovers: $showsCovers)
            more
        } label: { Label(T.lists.layout, systemImage: showsCovers ? "square.grid.2x2" : "list.bullet") }
    }
}

extension EnvironmentValues {
    /// Whether lists of series show as covers on this screen.
    @Entry var showsCovers = false
}
