import SwiftUI
import VendettaCore

extension View {
    /// The title of a tab, always small and next to the tracker's icon. The system would put it in the middle, or wherever buttons leave room.
    func tabTitle(_ title: String, tracker: Tracker, isShown: Bool = true) -> some View {
        modifier(TabTitle(title: title, tracker: tracker, isShown: isShown))
    }
}

private struct TabTitle: ViewModifier {
    let title: String
    let tracker: Tracker
    let isShown: Bool

    func body(content: Content) -> some View {
        content
            .navigationTitle(title)
            .navigationBarTitleDisplayMode(.inline)
            .modifier(BarColor())
            .toolbar {
                if isShown {
                    TrackerToolbarItem(tracker: tracker, title: title)
                    ToolbarItem(placement: .principal) { Color.clear.frame(width: 1, height: 1).accessibilityHidden(true) }
                }
            }
    }
}

/// For themes with a bar in a colour of its own.
struct BarColor: ViewModifier {
    @Environment(\.palette) private var palette

    func body(content: Content) -> some View {
        if let bar = palette.bar {
            content.toolbarBackground(bar, for: .navigationBar).toolbarBackground(.visible, for: .navigationBar)
                .toolbarColorScheme(palette.onBar.isBright ? .dark : .light, for: .navigationBar)
        } else { content }
    }
}
