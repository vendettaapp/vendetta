import SwiftUI
import UIKit

extension EnvironmentValues {
    /// Whether a sheet fades out while one of its sliders is moved, so that the page behind it shows what changes.
    // parity: reader.settings-fade
    @Entry var slidersFadeSheet = false
}

/// Rounds to steps by itself. The system's slider with steps vibrates at each of them, which is a constant buzz in a quick drag.
struct SliderRow<Label: View>: View {
    let name: String
    let symbol: String?
    let hasMenu: Bool
    let text: String
    let value: Double
    let range: ClosedRange<Double>
    let step: Double
    /// Whether the page behind the settings shows a difference.
    let showsPage: Bool
    let change: (Double) -> Void
    @ViewBuilder let label: Label
    @Environment(\.slidersFadeSheet) private var fadesSheet
    /// Where the finger is, between two steps.
    @State private var dragged: Double?
    /// The last step that was passed on, which `value` only follows after it was saved.
    @State private var changed: Double?
    /// Whether a finger is on it. Let go of quickly, the system's slider still moves on by itself.
    @State private var isTouched = false

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            LabeledContent { Text(text) } label: { label }
            Slider(value: Binding(get: { dragged ?? value }, set: {
                dragged = $0
                let rounded = min(range.lowerBound + (($0 - range.lowerBound) / step).rounded() * step, range.upperBound)
                guard abs(rounded - (changed ?? value)) > step / 100 else { return }
                changed = rounded
                change(rounded)
            }), in: range) { isEditing in
                isTouched = isEditing
                if isEditing { dragged = dragged ?? value }
            }
                .task(id: isTouched ? nil : dragged) {
                    guard !isTouched, dragged != nil else { return }
                    try? await Task.sleep(for: .seconds(0.12))
                    guard !Task.isCancelled else { return }
                    // Glides to the step that it stands for now.
                    withAnimation(.snappy(duration: 0.2)) { (dragged, changed) = (nil, nil) }
                }
                .accessibilityRepresentation {
                    Slider(value: Binding(get: { value }, set: { if $0 != value { change($0) } }), in: range, step: step)
                        .accessibilityLabel(name)
                        .accessibilityValue(text)
                }
        }
        .background { if fadesSheet, showsPage { SheetFader(shown: .init(name: name, symbol: symbol, hasMenu: hasMenu, text: text, value: dragged ?? value, range: range), isMoving: dragged != nil) } }
    }
}

/// What the slider above a hidden sheet shows.
@Observable
private final class SliderPreview {
    struct Shown: Equatable {
        let name: String
        let symbol: String?
        /// Whether a menu stands behind the name.
        let hasMenu: Bool
        let text: String
        let value: Double
        let range: ClosedRange<Double>
    }
    var shown: Shown
    var isHeld = true
    init(_ shown: Shown) { self.shown = shown }
}

/// Looks like the slider that fades out with the sheet.
private struct SliderPreviewView: View {
    let preview: SliderPreview
    @Environment(\.palette) private var palette

    var body: some View {
        let shown = preview.shown
        VStack(alignment: .leading, spacing: 4) {
            LabeledContent { Text(shown.text) } label: {
                // As in a list, where the symbols don't make a row taller.
                HStack(spacing: 0) {
                    Text(shown.name)
                    if shown.hasMenu { Image(systemName: "ellipsis").fontWeight(.semibold).foregroundStyle(.tint).frame(width: 36, height: 1) }
                }
                .padding(.leading, shown.symbol == nil ? 0 : 40)
                .overlay(alignment: .leading) { if let symbol = shown.symbol { Image(systemName: symbol).imageScale(.large).foregroundStyle(.tint).frame(width: 24) } }
            }
            Slider(value: .constant(shown.value), in: shown.range).opacity(showsKnob ? 1 : 0)
                .background { track.opacity(showsKnob ? 0 : 1) }
                .animation(.easeOut(duration: 0.15), value: showsKnob)
        }
        .padding(.horizontal, SheetFader.inset.width)
        .padding(.vertical, SheetFader.inset.height)
        .background(palette.group, in: .rect(cornerRadius: 22))
        .ignoresSafeArea()
    }

    /// Since iOS 26 the system draws the knob under a finger as glass above everything, also above this. A second one would trail behind in it.
    private var showsKnob: Bool { if #available(iOS 26, *) { !preview.isHeld } else { true } }
    /// The system's line without a knob.
    private var track: some View {
        GeometryReader { place in
            let (range, knob) = (preview.shown.range, 37.0)
            let part = (preview.shown.value - range.lowerBound) / (range.upperBound - range.lowerBound)
            Capsule().fill(Color(.tertiarySystemFill))
                .overlay(alignment: .leading) { Rectangle().fill(.tint).frame(width: knob / 2 + (place.size.width - knob) * part) }
                .clipShape(.capsule)
                .frame(height: 6).frame(maxHeight: .infinity)
        }
    }
}

/// Behind a slider: while it is moved, a copy shows above the sheet, exactly where the slider is, and the sheet fades out. A clear background isn't
/// enough for that, because the system has glass below it.
private struct SheetFader: UIViewRepresentable {
    static let inset = CGSize(width: 16, height: 10)
    let shown: SliderPreview.Shown
    let isMoving: Bool

    func makeUIView(context: Context) -> UIView {
        let view = Place { [coordinator = context.coordinator] view in
            // The slider itself only tells after it came to rest.
            guard let container = coordinator.findContainer(of: view) else { return }
            container.addGestureRecognizer(coordinator.touches)
        }
        view.isUserInteractionEnabled = false
        return view
    }
    func updateUIView(_ view: UIView, context: Context) {
        if isMoving { context.coordinator.show(shown, at: view, context.environment) } else { context.coordinator.hide(shown) }
    }
    static func dismantleUIView(_ view: UIView, coordinator: Coordinator) {
        coordinator.hide(nil)
        coordinator.touches.view?.removeGestureRecognizer(coordinator.touches)
    }
    func makeCoordinator() -> Coordinator { Coordinator() }

    /// Tells when it is on the screen.
    private final class Place: UIView {
        private let onShown: (UIView) -> Void
        init(onShown: @escaping (UIView) -> Void) {
            self.onShown = onShown
            super.init(frame: .zero)
        }
        required init?(coder: NSCoder) { nil }
        override func didMoveToWindow() {
            super.didMoveToWindow()
            if window != nil { onShown(self) }
        }
    }

    @MainActor
    final class Coordinator {
        private(set) lazy var touches = TouchObserver { [weak self] in self?.preview?.isHeld = $0 }
        private var host: UIViewController?
        private var preview: SliderPreview?
        /// What hides the sheet, and the shade that the system puts between a tall sheet and the page. The system sets their own opacity back whenever
        /// something changes behind the sheet, which is at every step of the slider.
        private var masks: [UIView] = []

        func show(_ shown: SliderPreview.Shown, at slider: UIView, _ environment: EnvironmentValues) {
            if let preview {
                if preview.shown != shown { preview.shown = shown }
                return
            }
            guard let container = findContainer(of: slider) else { return }
            let preview = SliderPreview(shown)
            let controller = UIHostingController(rootView: SliderPreviewView(preview: preview).environment(\.self, environment))
            guard let host = controller.view else { return }
            host.backgroundColor = .clear
            host.isUserInteractionEnabled = false
            host.accessibilityElementsHidden = true
            // A sheet at half height is drawn a little smaller.
            let frame = slider.convert(slider.bounds, to: container)
            let scale = slider.bounds.width > 0 ? frame.width / slider.bounds.width : 1
            host.bounds = CGRect(origin: .zero, size: slider.bounds.insetBy(dx: -SheetFader.inset.width, dy: -SheetFader.inset.height).size)
            host.transform = CGAffineTransform(scaleX: scale, y: scale)
            host.center = CGPoint(x: frame.midX, y: frame.midY)
            masks = container.subviews.map { view in
                let mask = UIView(frame: CGRect(x: -5000, y: -5000, width: 10_000, height: 10_000))
                mask.backgroundColor = .black
                view.mask = mask
                return mask
            }
            container.addSubview(host)
            (self.host, self.preview) = (controller, preview)
            UIView.animate(withDuration: 0.2) { [masks] in masks.forEach { $0.alpha = 0 } }
        }
        /// Nil if the slider is gone, where nothing moves any more.
        func hide(_ last: SliderPreview.Shown?) {
            guard let host, let preview else { return }
            let container = host.view.superview
            if let last { withAnimation(.snappy(duration: 0.2)) { preview.shown = last } }
            let masks = masks
            (self.host, self.preview, self.masks) = (nil, nil, [])
            UIView.animate(withDuration: last == nil ? 0 : 0.2) { masks.forEach { $0.alpha = 1 } } completion: { _ in
                host.view.removeFromSuperview()
                // Not those of a slider that was taken in the meantime.
                for view in container?.subviews ?? [] { if let mask = view.mask, masks.contains(mask) { view.mask = nil } }
            }
        }
        /// The view that has the whole sheet with its background, and the shade behind it.
        func findContainer(of view: UIView) -> UIView? {
            sequence(first: view as UIResponder, next: \.next).lazy.compactMap { ($0 as? UIViewController)?.presentationController?.containerView }.first
        }
    }
}

/// Tells when a finger comes and goes, and leaves the touch to everything else.
private final class TouchObserver: UIGestureRecognizer, UIGestureRecognizerDelegate {
    private let onChange: (Bool) -> Void
    init(onChange: @escaping (Bool) -> Void) {
        self.onChange = onChange
        super.init(target: nil, action: nil)
        (cancelsTouchesInView, delaysTouchesEnded, delegate) = (false, false, self)
    }
    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent) { onChange(true) }
    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent) { end() }
    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent) { end() }
    private func end() {
        onChange(false)
        state = .failed
    }
    func gestureRecognizer(_ recognizer: UIGestureRecognizer, shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer) -> Bool { true }
}
