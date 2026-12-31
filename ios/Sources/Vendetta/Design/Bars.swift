import SwiftUI
import VendettaCore

extension View {
    /// The title of a tab, always small and next to the tracker's icon. The system would put it in the middle, or wherever buttons leave room.
    func tabTitle(_ title: String, tracker: Tracker, isShown: Bool = true) -> some View {
        modifier(TabTitle(title: title, tracker: tracker, isShown: isShown))
    }
    /// A title that shrinks before it is cut off between buttons.
    func shrinkingTitle(_ title: String) -> some View {
        navigationTitle(title).navigationBarTitleDisplayMode(.inline).toolbar {
            ToolbarItem(placement: .principal) {
                // Titles of the system don't grow with large text either.
                Text(title).font(.headline).lineLimit(1).minimumScaleFactor(0.6).dynamicTypeSize(.large).accessibilityAddTraits(.isHeader)
            }
        }
    }
}

private struct TabTitle: ViewModifier {
    let title: String
    let tracker: Tracker
    let isShown: Bool
    @Environment(\.verticalBarEdge) private var verticalBarEdge
    @Environment(\.horizontalSizeClass) private var widthClass
    /// On an iPad the tabs are in the middle of the bar. Any title there, even an empty one, would get a row of its own below them.
    private var hasTabsInBar: Bool { if #available(iOS 18, *) { UIDevice.current.userInterfaceIdiom == .pad && widthClass == .regular } else { false } }

    func body(content: Content) -> some View {
        content
            .modifier(WithoutBarTitle(isActive: isShown && hasTabsInBar))
            .navigationTitle(title)
            .navigationBarTitleDisplayMode(.inline)
            .modifier(BarColor())
            .toolbar {
                if isShown {
                    TrackerToolbarItem(tracker: tracker, title: title)
                    // In a narrow column only the icon has room. The system then shows the title above the content.
                    if verticalBarEdge == nil, !hasTabsInBar { ToolbarItem(placement: .principal) { Color.clear.frame(width: 1, height: 1).accessibilityHidden(true) } }
                }
            }
    }
}

private struct WithoutBarTitle: ViewModifier {
    let isActive: Bool
    func body(content: Content) -> some View {
        if #available(iOS 18, *) { content.toolbar(removing: isActive ? .title : nil) } else { content }
    }
}

extension EnvironmentValues {
    /// The side where the system stacks toolbar and tabs in a column instead of a bar at the top and one at the bottom, as on a folding iPhone.
    // parity: app.wide
    var verticalBarEdge: HorizontalEdge? { if #available(iOS 27.1, *) { toolbarVerticalEdge } else { nil } }
}

extension ToolbarContent {
    /// Goes into the column of buttons where the system has one. Without this, anything but a plain button stays above the content.
    @ToolbarContentBuilder func fitsVerticalBar() -> some ToolbarContent {
        if #available(iOS 27.1, *) { axisBehavior(.verticalPreferred) } else { self }
    }
}

/// For themes with a bar in a color of its own.
struct BarColor: ViewModifier {
    @Environment(\.palette) private var palette

    func body(content: Content) -> some View {
        if let bar = palette.bar {
            content.toolbarBackground(bar, for: .navigationBar).toolbarBackground(.visible, for: .navigationBar)
                .toolbarColorScheme(palette.onBar.isBright ? .dark : .light, for: .navigationBar)
        } else { content }
    }
}
