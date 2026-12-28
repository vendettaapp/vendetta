import SwiftUI
import VendettaCore
import VisionKit

/// Shows a page with selectable text.
// parity: reader.text
struct PageText: View {
    let image: UIImage
    @State private var state = Phase.reading
    enum Phase { case reading, found, nothing }
    @Environment(\.dismiss) private var dismiss

    static var isSupported: Bool { ImageAnalyzer.isSupported }

    var body: some View {
        NavigationStack {
            SelectableText(image: image, state: $state)
                .ignoresSafeArea(edges: .bottom)
                .safeAreaInset(edge: .bottom) {
                    if state != .found {
                        HStack(spacing: 8) {
                            if state == .reading { ProgressView() }
                            Text(state == .reading ? T.reader.lookingForText : T.reader.noTextWasFoundOn)
                        }
                        .font(.footnote.weight(.semibold)).padding(.horizontal, 14).frame(minHeight: Sizes.chip)
                        .background(.regularMaterial, in: .capsule).padding(.bottom, 8)
                    }
                }
                .navigationTitle(T.reader.selectText)
                .navigationBarTitleDisplayMode(.inline)
                .toolbar { ToolbarItem(placement: .confirmationAction) { Button(T.common.done) { dismiss() } } }
        }
        .opaqueSheet([.large])
    }

    private struct SelectableText: UIViewRepresentable {
        let image: UIImage
        @Binding var state: Phase

        func makeUIView(context: Context) -> TextPageView { TextPageView(image) }
        func updateUIView(_ view: TextPageView, context: Context) {
            guard view.recognition == nil else { return }
            view.recognition = Task {
                var configuration = ImageAnalyzer.Configuration([.text])
                configuration.locales = ImageAnalyzer.supportedTextRecognitionLanguages
                var analysis: ImageAnalysis?
                do { analysis = try await ImageAnalyzer().analyze(image, configuration: configuration) } catch { Logbook.add(.warning, .reader, "The text of a page couldn't be recognized: \(error.logText)") }
                guard !Task.isCancelled else { return }
                view.interaction.analysis = analysis
                view.interaction.preferredInteractionTypes = .textSelection
                state = analysis?.hasResults(for: .text) == true ? .found : .nothing
            }
        }
        static func dismantleUIView(_ view: TextPageView, coordinator: ()) { view.recognition?.cancel() }
    }
}

/// A zoomable image with text selection.
private final class TextPageView: UIScrollView, UIScrollViewDelegate {
    let interaction = ImageAnalysisInteraction()
    var recognition: Task<Void, Never>?
    private let imageView: UIImageView
    private var laidOutSize = CGSize.zero

    init(_ image: UIImage) {
        imageView = UIImageView(image: image)
        super.init(frame: .zero)
        imageView.contentMode = .scaleAspectFit
        imageView.isUserInteractionEnabled = true
        imageView.addInteraction(interaction)
        addSubview(imageView)
        delegate = self
        maximumZoomScale = 4
    }
    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

    override func layoutSubviews() {
        super.layoutSubviews()
        guard bounds.width > 0, laidOutSize != bounds.size, let size = imageView.image?.size, size.width > 0 else { return }
        laidOutSize = bounds.size
        zoomScale = 1
        imageView.frame = CGRect(x: 0, y: 0, width: bounds.width, height: bounds.width * size.height / size.width)
        contentSize = imageView.frame.size
    }
    func viewForZooming(in scrollView: UIScrollView) -> UIView? { imageView }
}
