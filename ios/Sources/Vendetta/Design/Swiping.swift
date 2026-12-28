import SwiftUI
import UIKit

/// What a row does when it is swiped to one side.
struct SwipeAction {
    let title: String
    let symbol: String
    let color: Color
    let perform: () -> Void
}

extension View {
    // parity: app.screen-readers
    /// Swipes that do one thing at once, for rows that don't stand in a list of the system's. `background` keeps the sign below them from shining through.
    func swipeToAct(left: SwipeAction?, right: SwipeAction?, background: Color) -> some View { modifier(SwipeModifier(left: left, right: right, background: background)) }
}

private struct SwipeModifier: ViewModifier {
    let left, right: SwipeAction?
    let background: Color
    @State private var offset: CGFloat = 0
    /// Until the finger is gone, so that letting go isn't a tap.
    @State private var isSwiping = false
    /// How far it has to go.
    private let threshold: CGFloat = 70

    func body(content: Content) -> some View {
        let action = offset < 0 ? left : right
        content
            .disabled(isSwiping)
            .background(offset == 0 ? .clear : background)
            .offset(x: offset)
            .background(alignment: offset < 0 ? .trailing : .leading) {
                if offset != 0, let action {
                    Image(systemName: action.symbol).font(.title3.weight(.semibold)).foregroundStyle(isPastThreshold ? .white : action.color)
                        .scaleEffect(isPastThreshold ? 1.1 : 0.9)
                        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: offset < 0 ? .trailing : .leading)
                        .padding(.horizontal, 24)
                        .background(action.color.opacity(isPastThreshold ? 1 : 0.18))
                        .animation(.snappy(duration: 0.15), value: isPastThreshold)
                        .accessibilityHidden(true)
                }
            }
            .clipped()
            .selectionFeedback(isPastThreshold)
            .modifier(SwipeGesture(isOn: left != nil || right != nil, starts: { $0 < 0 ? left != nil : right != nil }, moved: move, ended: end))
            .accessibilityActions {
                ForEach([left, right].compactMap(\.self), id: \.title) { action in Button(action.title, action: action.perform) }
            }
    }

    private var isPastThreshold: Bool { abs(offset) >= threshold }

    private func move(_ distance: CGFloat) {
        isSwiping = true
        let distance = distance < 0 ? (left == nil ? 0 : distance) : (right == nil ? 0 : distance)
        // It gets heavier once it has gone far enough.
        let over = max(0, abs(distance) - threshold)
        offset = (min(abs(distance), threshold) + over * 0.3) * (distance < 0 ? -1 : 1)
    }
    private func end(_ isDone: Bool) {
        let action = isDone && isPastThreshold ? (offset < 0 ? left : right) : nil
        withAnimation(.snappy) { offset = 0 }
        action?.perform()
        Task {
            try? await Task.sleep(for: .milliseconds(150))
            isSwiping = false
        }
    }
}

/// Sideways only, so that the page still scrolls under the finger.
private struct SwipeGesture: ViewModifier {
    let isOn: Bool
    let starts: (CGFloat) -> Bool
    let moved: (CGFloat) -> Void
    let ended: (Bool) -> Void

    func body(content: Content) -> some View {
        if !isOn {
            content
        } else if #available(iOS 18, *) {
            content.gesture(SwipePan(starts: starts, moved: moved, ended: ended))
        } else {
            content.modifier(SwipeDrag(starts: starts, moved: moved, ended: ended))
        }
    }
}

@available(iOS 18, *)
private struct SwipePan: UIGestureRecognizerRepresentable {
    let starts: (CGFloat) -> Bool
    let moved: (CGFloat) -> Void
    let ended: (Bool) -> Void

    final class Coordinator: NSObject, UIGestureRecognizerDelegate {
        var starts: (CGFloat) -> Bool = { _ in false }
        func gestureRecognizerShouldBegin(_ gesture: UIGestureRecognizer) -> Bool {
            guard let pan = gesture as? UIPanGestureRecognizer, let window = pan.view?.window else { return false }
            let speed = pan.velocity(in: window)
            // From the edge, a swipe leads back.
            return abs(speed.x) > abs(speed.y) * 1.5 && starts(speed.x) && pan.location(in: window).x > 28
        }
    }
    func makeCoordinator(converter: CoordinateSpaceConverter) -> Coordinator { Coordinator() }
    func makeUIGestureRecognizer(context: Context) -> UIPanGestureRecognizer {
        let pan = UIPanGestureRecognizer()
        pan.maximumNumberOfTouches = 1
        pan.delegate = context.coordinator
        context.coordinator.starts = starts
        return pan
    }
    func updateUIGestureRecognizer(_ pan: UIPanGestureRecognizer, context: Context) { context.coordinator.starts = starts }
    func handleUIGestureRecognizerAction(_ pan: UIPanGestureRecognizer, context: Context) {
        switch pan.state {
        case .began, .changed: moved(pan.translation(in: pan.view?.window).x)
        case .ended: ended(true)
        case .cancelled, .failed: ended(false)
        default: break
        }
    }
}

/// Before iOS 18, a drag of SwiftUI's that lets go of what turns out to be scrolling.
private struct SwipeDrag: ViewModifier {
    let starts: (CGFloat) -> Bool
    let moved: (CGFloat) -> Void
    let ended: (Bool) -> Void
    @State private var isSideways: Bool?
    @GestureState private var isHeld = false

    func body(content: Content) -> some View {
        content.simultaneousGesture(
            DragGesture(minimumDistance: 20)
                .updating($isHeld) { _, held, _ in held = true }
                .onChanged { drag in
                    let way = drag.translation
                    if isSideways == nil { isSideways = abs(way.width) > abs(way.height) * 2 && starts(way.width) && drag.startLocation.x > 28 }
                    if isSideways == true { moved(way.width) }
                }
                .onEnded { _ in finish(true) }
        )
        // Scrolling can take the touch away without an end.
        .onChange(of: isHeld) { if !isHeld { finish(false) } }
    }
    private func finish(_ isDone: Bool) {
        if isSideways == true { ended(isDone) }
        isSideways = nil
    }
}
