import SwiftUI
import VendettaCore

/// What scrolls left and right, and only that. The one place with a horizontal ScrollView, see scripts/parity.ts.
struct Sideways<Content: View>: View {
    var margin = Sizes.margin
    @ViewBuilder let content: Content
    @Environment(\.verticalBarEdge) private var verticalBarEdge

    var body: some View {
        ScrollView(.horizontal, showsIndicators: false) { content }
            .contentMargins(.horizontal, margin, for: .scrollContent)
            .scrollBounceBehavior(.basedOnSize, axes: .vertical)
            .withoutRefresh()
            // A row that reaches the column continues below the clock and the buttons there, which nobody can read on a cover.
            .padding(verticalBarEdge == .leading ? .leading : .trailing, verticalBarEdge == nil ? 0 : 1)
    }
}

/// A page that is pulled down to load it again. `refreshable` alone hands that on to everything inside, and to all sheets that open
/// from there: rows that only go sideways could then be dragged down too, and reader or settings reloaded the page behind them.
struct RefreshingScroll<Content: View>: View {
    let refresh: @Sendable () async -> Void
    @ViewBuilder let content: Content
    @State private var spinner = RefreshController()
    @Environment(\.isInSheet) private var isInSheet

    var body: some View {
        // Pulling at a sheet moves the sheet, which a scroll view that refreshes keeps from happening.
        if isInSheet { ScrollView { content.withoutRefresh() } } else {
            ScrollView { content.withoutRefresh().background(alignment: .top) { ScrollViewFinder(spinner: spinner).frame(width: 0, height: 0) } }
                .refreshable {
                    await refresh()
                    Task { await spinner.endRefreshing() }
                }
        }
    }
}

/// What the system leaves to do around the spinner of a page that is pulled.
private final class RefreshController {
    private weak var scroll: UIScrollView?
    private var watch: NSKeyValueObservation?
    private var waiting: Set<ObjectIdentifier> = []

    func attach(_ view: UIView) {
        var above: UIView? = view
        while let current = above, !(current is UIScrollView) { above = current.superview }
        guard let found = above as? UIScrollView, found !== scroll else { return }
        scroll = found
        // Pictures at the top grow over it.
        watch = found.observe(\.refreshControl, options: .initial) { scroll, _ in
            MainActor.assumeIsolated { scroll.refreshControl?.layer.zPosition = 100 }
        }
        // They come with the animation that opens the page.
        Task { [weak self] in
            for wait in [0, 0.4, 1] {
                try? await Task.sleep(for: .seconds(wait))
                self?.keepOffset()
            }
        }
    }

    /// Pages that grew out of a cover also go back when they are pulled down, while the same pull loads them again. The page itself comes
    /// first. Without this gesture, swiping from the side would stop working as well.
    /// UIKit has `interactiveDismissShouldBegin` for this, but SwiftUI's zoom, which these pages use, doesn't hand it on, so the gesture
    /// has to be found by its name. Should iOS rename it, a pull at the top closes the page again and nothing else happens.
    private func keepOffset() {
        guard let scroll else { return }
        var above: UIView? = scroll
        while let current = above {
            for gesture in current.gestureRecognizers ?? [] where gesture.name?.hasSuffix("ZoomInteractiveDismissSwipeDown") == true && !waiting.contains(ObjectIdentifier(gesture)) {
                waiting.insert(ObjectIdentifier(gesture))
                gesture.require(toFail: scroll.panGestureRecognizer)
            }
            above = current.superview
        }
    }

    /// iOS takes the spinner's space away without moving the page back when the content changes at the same time.
    func endRefreshing() async {
        try? await Task.sleep(for: .milliseconds(350))
        guard let scroll, !scroll.isTracking, scroll.refreshControl?.isRefreshing != true else { return }
        let top = -scroll.adjustedContentInset.top
        if scroll.contentOffset.y < top { scroll.setContentOffset(CGPoint(x: scroll.contentOffset.x, y: top), animated: true) }
    }
}

private struct ScrollViewFinder: UIViewRepresentable {
    let spinner: RefreshController

    final class FinderView: UIView {
        var spinner: RefreshController?
        override func didMoveToWindow() {
            super.didMoveToWindow()
            if window != nil { spinner?.attach(self) }
        }
    }
    func makeUIView(context: Context) -> FinderView {
        let view = FinderView()
        view.isUserInteractionEnabled = false
        view.spinner = spinner
        return view
    }
    func updateUIView(_ view: FinderView, context: Context) {}
}

extension EnvironmentValues {
    @Entry var isInSheet = false
}

extension View {
    /// A picture that stands at the top of the screen grows when the page is pulled down, so that there is never a gap above it.
    func stretches() -> some View {
        visualEffect { content, place in
            let gap = max(0, place.frame(in: .global).minY), height = max(1, place.size.height)
            return content.scaleEffect((height + gap) / height, anchor: .bottom)
        }
    }
}

extension View {
    /// Rows in a sheet that opens in the middle of them.
    func opens<ID: Hashable>(at row: ID?, _ proxy: ScrollViewProxy) -> some View {
        task {
            guard let row else { return }
            proxy.scrollTo(row, anchor: .center)
            // Before that the sheet may have no size, as on iPad and unfolded, and then nothing scrolls.
            try? await Task.sleep(for: .seconds(0.05))
            proxy.scrollTo(row, anchor: .center)
        }
    }
}

extension View {
    @ViewBuilder
    fileprivate func withoutRefresh() -> some View {
        // Only readable as far as the compiler knows, and there is no other way to keep `refreshable` from reaching what is inside.
        // Should that end, rows and sheets can be pulled down again and nothing else happens.
        if let path = \EnvironmentValues.refresh as? WritableKeyPath<EnvironmentValues, RefreshAction?> { environment(path, nil) } else { self }
    }
}
