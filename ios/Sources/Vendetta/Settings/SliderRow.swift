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

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            LabeledContent { Text(text) } label: { label }
            Slider(value: Binding(get: { dragged ?? value }, set: {
                dragged = $0
                let rounded = min(range.lowerBound + (($0 - range.lowerBound) / step).rounded() * step, range.upperBound)
                if abs(rounded - value) > step / 100 { change(rounded) }
            }), in: range) { isEditing in dragged = isEditing ? dragged ?? value : nil }
                .accessibilityRepresentation {
                    Slider(value: Binding(get: { value }, set: { if $0 != value { change($0) } }), in: range, step: step)
                        .accessibilityLabel(name)
                        .accessibilityValue(text)
                }
        }
        .background { if fadesSheet, showsPage { SheetFader(preview: dragged.map { SliderPreview(name: name, symbol: symbol, text: text, value: $0, range: range) }) } }
    }
}

/// Looks like the slider that fades out with the sheet.
private struct SliderPreview: View {
    let name: String
    let symbol: String?
    let text: String
    let value: Double
    let range: ClosedRange<Double>
    @Environment(\.palette) private var palette

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            LabeledContent { Text(text) } label: {
                // As in a list.
                HStack(spacing: 16) {
                    if let symbol { Image(systemName: symbol).imageScale(.large).foregroundStyle(.tint).frame(width: 24) }
                    Text(name)
                }
            }
            Slider(value: .constant(value), in: range)
        }
        .padding(.horizontal, SheetFader.inset.width)
        .padding(.vertical, SheetFader.inset.height)
        .background(palette.group, in: .rect(cornerRadius: 22))
        .ignoresSafeArea()
    }
}

/// Behind a slider: while there is a preview, it shows above the sheet, exactly where the slider is, and the sheet fades out. A clear background isn't
/// enough for that, because the system has glass below it.
private struct SheetFader: UIViewRepresentable {
    static let inset = CGSize(width: 16, height: 10)
    let preview: SliderPreview?

    func makeUIView(context: Context) -> UIView {
        let view = UIView()
        view.isUserInteractionEnabled = false
        return view
    }
    func updateUIView(_ view: UIView, context: Context) {
        if let preview { context.coordinator.show(AnyView(preview.environment(\.self, context.environment)), at: view) } else { context.coordinator.hide(isAnimated: true) }
    }
    static func dismantleUIView(_ view: UIView, coordinator: Coordinator) { coordinator.hide(isAnimated: false) }
    func makeCoordinator() -> Coordinator { Coordinator() }

    @MainActor
    final class Coordinator {
        private var host: UIHostingController<AnyView>?
        /// What hides the sheet, and the shade that the system puts between a tall sheet and the page. The system sets their own opacity back whenever
        /// something changes behind the sheet, which is at every step of the slider.
        private var masks: [UIView] = []

        func show(_ preview: AnyView, at slider: UIView) {
            if let host { return host.rootView = preview }
            guard let container = findContainer(of: slider) else { return }
            let host = UIHostingController(rootView: preview)
            host.view.backgroundColor = .clear
            host.view.isUserInteractionEnabled = false
            host.view.accessibilityElementsHidden = true
            // A sheet at half height is drawn a little smaller.
            let frame = slider.convert(slider.bounds, to: container)
            let scale = slider.bounds.width > 0 ? frame.width / slider.bounds.width : 1
            host.view.bounds = CGRect(origin: .zero, size: slider.bounds.insetBy(dx: -SheetFader.inset.width, dy: -SheetFader.inset.height).size)
            host.view.transform = CGAffineTransform(scaleX: scale, y: scale)
            host.view.center = CGPoint(x: frame.midX, y: frame.midY)
            masks = container.subviews.map { view in
                let mask = UIView(frame: CGRect(x: -5000, y: -5000, width: 10_000, height: 10_000))
                mask.backgroundColor = .black
                view.mask = mask
                return mask
            }
            container.addSubview(host.view)
            self.host = host
            UIView.animate(withDuration: 0.2) { [masks] in masks.forEach { $0.alpha = 0 } }
        }
        func hide(isAnimated: Bool) {
            guard let host else { return }
            let container = host.view.superview
            let masks = masks
            (self.host, self.masks) = (nil, [])
            UIView.animate(withDuration: isAnimated ? 0.2 : 0) { masks.forEach { $0.alpha = 1 } } completion: { _ in
                host.view.removeFromSuperview()
                // Not those of a slider that was taken in the meantime.
                for view in container?.subviews ?? [] { if let mask = view.mask, masks.contains(mask) { view.mask = nil } }
            }
        }
        /// The view that has the whole sheet with its background, and the shade behind it.
        private func findContainer(of view: UIView) -> UIView? {
            sequence(first: view as UIResponder, next: \.next).lazy.compactMap { ($0 as? UIViewController)?.presentationController?.containerView }.first
        }
    }
}
