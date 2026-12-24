import SwiftUI
import UIKit
import VendettaCore

/// One page, or half of one: its picture, or how loading it is going.
// parity: reader.fit
final class PageView: UIView {
    let page: ReaderPage
    let part: LeafPart
    private let model: ReaderModel
    /// The picture is there.
    var onLoad: (() -> Void)?
    private let picture = SlicedImage()
    private let spinner = UIActivityIndicatorView(style: .medium)
    private let ring = LoadingRing()
    private var retry: UIButton?
    private var task: Task<Void, Never>?

    init(_ page: ReaderPage, _ part: LeafPart = .whole, model: ReaderModel) {
        (self.page, self.part, self.model) = (page, part, model)
        super.init(frame: .zero)
        spinner.color = .gray
        addSubview(picture)
        addSubview(spinner)
        addSubview(ring)
        isAccessibilityElement = true
        accessibilityTraits = .image
        accessibilityLabel = T.reader.page(number: page.index + 1)
        let treatment = model.treatment(part)
        // Whoever made this view also works out its size.
        if let ready = model.store.ready(page, treatment) { show(ready) } else { load() }
    }
    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

    deinit { task?.cancel() }

    /// Height divided by width. A usual page until the real one is known.
    var shape: CGFloat {
        guard let shape = page.shape else { return 1.45 }
        return switch part {
        case .whole: shape
        case .left, .right: shape * 2
        case .rotated: 1 / max(shape, 0.01)
        }
    }

    private func show(_ ready: Picture) {
        picture.show(ready)
        page.isLoaded = true
        ring.part = 0
        model.findPaper(page)
    }

    func load() {
        spinner.startAnimating()
        page.onProgress = { [weak self] part in
            // Until something came, there is only the wait.
            guard let self, !page.isLoaded, part > 0 else { return }
            spinner.stopAnimating()
            ring.part = part
        }
        ring.part = page.progress
        if page.progress > 0 { spinner.stopAnimating() }
        model.failed.remove(self)
        retry?.removeFromSuperview()
        retry = nil
        isAccessibilityElement = true
        task?.cancel()
        task = Task { [weak self, page, part, model] in
            while !Task.isCancelled {
                do {
                    let ready = try await model.store.picture(page, model.treatment(part))
                    guard let self, !Task.isCancelled else { return }
                    spinner.stopAnimating()
                    show(ready)
                    onLoad?()
                    return
                } catch {
                    guard !Task.isCancelled else { return }
                    if error is CancellationError || (error as? URLError)?.code == .cancelled {
                        // Dropped for a page that seemed more important.
                        if self == nil { return }
                        try? await Task.sleep(for: .seconds(0.3))
                    } else {
                        self?.showRetry(error.core)
                        return
                    }
                }
            }
        }
    }

    private func showRetry(_ error: CoreError) {
        model.failed.add(self)
        spinner.stopAnimating()
        ring.part = 0
        var config = UIButton.Configuration.gray()
        config.title = error.check == nil ? T.reader.loadPageAgain(number: page.index + 1) : T.common.openCheck
        config.subtitle = error.detail
        config.titleAlignment = .center
        config.image = UIImage(systemName: "arrow.clockwise")
        config.imagePadding = 8
        config.cornerStyle = .large
        config.contentInsets = NSDirectionalEdgeInsets(top: 12, leading: 16, bottom: 12, trailing: 16)
        let button = UIButton(configuration: config, primaryAction: UIAction { [weak self] _ in
            SiteCheck.shared.allow(error.check)
            self?.model.loadFailedPages()
        })
        addSubview(button)
        retry = button
        isAccessibilityElement = false
        setNeedsLayout()
    }

    /// VoiceOver swipes with three fingers. Strips scroll by themselves.
    override func accessibilityScroll(_ direction: UIAccessibilityScrollDirection) -> Bool {
        if model.mode.isStrip() { return super.accessibilityScroll(direction) }
        let isMirrored = model.mode == .rightToLeft
        switch direction {
        case .left: model.turn(isMirrored ? -1 : 1)
        case .right: model.turn(isMirrored ? 1 : -1)
        case .up, .next: model.turn(1)
        case .down, .previous: model.turn(-1)
        @unknown default: return false
        }
        return true
    }

    override func willMove(toSuperview newSuperview: UIView?) {
        super.willMove(toSuperview: newSuperview)
        if newSuperview == nil { task?.cancel() }
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        picture.frame = bounds
        spinner.center = CGPoint(x: bounds.midX, y: bounds.midY)
        if let retry {
            // How high it gets depends on where its text wraps, so the width comes first.
            let width = min(retry.systemLayoutSizeFitting(UIView.layoutFittingCompressedSize).width, bounds.width - 48)
            let room = CGSize(width: width, height: UIView.layoutFittingCompressedSize.height)
            retry.bounds.size = retry.systemLayoutSizeFitting(room, withHorizontalFittingPriority: .required, verticalFittingPriority: .fittingSizeLevel)
        }
        ring.center = spinner.center
        retry?.center = spinner.center
    }
}

/// Fills as a page arrives.
// parity: reader.loading-ring
private final class LoadingRing: UIView {
    private let (track, filled) = (CAShapeLayer(), CAShapeLayer())
    /// From 0, where there is nothing to see, to 1.
    var part = 0.0 {
        didSet {
            isHidden = part <= 0
            filled.strokeEnd = part
        }
    }

    init() {
        super.init(frame: CGRect(x: 0, y: 0, width: 34, height: 34))
        isHidden = true
        isUserInteractionEnabled = false
        for layer in [track, filled] {
            layer.path = UIBezierPath(arcCenter: CGPoint(x: 17, y: 17), radius: 15, startAngle: -.pi / 2, endAngle: .pi * 1.5, clockwise: true).cgPath
            (layer.fillColor, layer.lineWidth, layer.lineCap) = (nil, 3, .round)
            self.layer.addSublayer(layer)
        }
        // Seen on black as on white.
        track.strokeColor = UIColor.gray.withAlphaComponent(0.3).cgColor
        filled.strokeColor = UIColor.gray.cgColor
        filled.strokeEnd = 0
    }
    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }
}
