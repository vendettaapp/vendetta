import SwiftUI
import VendettaCore
import VisionKit

/// A page whose text can be selected, copied, looked up and translated.
// parity: reader.text
struct PageText: View {
    let image: UIImage
    @State private var state = Phase.reading
    enum Phase { case reading, found, nothing }
    @Environment(\.dismiss) private var dismiss

    static var isSupported: Bool { ImageAnalyzer.isSupported }

    var body: some View {
        NavigationStack {
            Selectable(image: image, state: $state)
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
        .solidSheet([.large])
    }

    private struct Selectable: UIViewRepresentable {
        let image: UIImage
        @Binding var state: Phase

        func makeUIView(context: Context) -> TextPage { TextPage(image) }
        func updateUIView(_ view: TextPage, context: Context) {
            guard view.work == nil else { return }
            view.work = Task {
                var wanted = ImageAnalyzer.Configuration([.text])
                wanted.locales = ImageAnalyzer.supportedTextRecognitionLanguages
                var found: ImageAnalysis?
                do { found = try await ImageAnalyzer().analyze(image, configuration: wanted) } catch { Device.logger.error("no text: \(error, privacy: .public)") }
                guard !Task.isCancelled else { return }
                view.interaction.analysis = found
                view.interaction.preferredInteractionTypes = .textSelection
                state = found?.hasResults(for: .text) == true ? .found : .nothing
            }
        }
        static func dismantleUIView(_ view: TextPage, coordinator: ()) { view.work?.cancel() }
    }
}

/// As wide as the sheet, or whole when it fits, and it can be zoomed.
private final class TextPage: UIScrollView, UIScrollViewDelegate {
    let interaction = ImageAnalysisInteraction()
    var work: Task<Void, Never>?
    private let picture: UIImageView
    private var laidOut = CGSize.zero

    init(_ image: UIImage) {
        picture = UIImageView(image: image)
        super.init(frame: .zero)
        picture.contentMode = .scaleAspectFit
        picture.isUserInteractionEnabled = true
        picture.addInteraction(interaction)
        addSubview(picture)
        delegate = self
        maximumZoomScale = 4
    }
    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

    override func layoutSubviews() {
        super.layoutSubviews()
        guard bounds.width > 0, laidOut != bounds.size, let size = picture.image?.size, size.width > 0 else { return }
        laidOut = bounds.size
        zoomScale = 1
        picture.frame = CGRect(x: 0, y: 0, width: bounds.width, height: bounds.width * size.height / size.width)
        contentSize = picture.frame.size
    }
    func viewForZooming(in scrollView: UIScrollView) -> UIView? { picture }
}
