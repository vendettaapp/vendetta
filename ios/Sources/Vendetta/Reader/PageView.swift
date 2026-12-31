import SwiftUI
import UIKit
import VendettaCore

/// Shows a page or half of one, or its loading progress or error.
// parity: reader.fit
final class PageView: UIView {
    let page: ReaderPage
    let region: PageRegion
    private let model: ReaderModel
    /// Called when the image is loaded.
    var onSettled: (() -> Void)?
    private let imageView = SlicedImageView()
    private let spinner = UIActivityIndicatorView(style: .medium)
    private let ring = LoadingRing()
    /// Says which page is loading.
    private let numberLabel = UILabel()
    /// Says what the page is waiting for if that takes a while.
    private let stageLabel = UILabel()
    private var retryButton: UIButton?
    private var error: CoreError?
    private var hasImage = false
    private var sourceButton: UIButton?
    private var isWaiting = false
    private var isSlow = false
    private var loadTask: Task<Void, Never>?
    private var decodedPage: DecodedPage?
    /// Shows the page sharper while someone looks closer.
    private var fullResolutionTask: Task<Void, Never>?
    private var slowTask: Task<Void, Never>?

    init(_ page: ReaderPage, _ region: PageRegion = .whole, model: ReaderModel) {
        (self.page, self.region, self.model) = (page, region, model)
        super.init(frame: .zero)
        spinner.color = .gray
        addSubview(imageView)
        addSubview(spinner)
        addSubview(ring)
        numberLabel.text = "\(page.index + 1)"
        (numberLabel.font, numberLabel.textColor) = (.monospacedDigitSystemFont(ofSize: 34, weight: .semibold), .gray)
        numberLabel.sizeToFit()
        addSubview(numberLabel)
        (stageLabel.font, stageLabel.textColor) = (.preferredFont(forTextStyle: .footnote), .gray)
        (stageLabel.textAlignment, stageLabel.numberOfLines, stageLabel.isHidden) = (.center, 0, true)
        addSubview(stageLabel)
        isAccessibilityElement = true
        accessibilityTraits = .image
        accessibilityLabel = T.reader.page(number: page.index + 1)
        let options = model.renderOptions(page, region)
        page.views.add(self)
        // `onSettled` isn't called for a cached page, as its size is known already.
        if let decodedPage = model.loader.cachedPage(page, options) { show(decodedPage) } else { load() }
    }
    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

    deinit {
        loadTask?.cancel()
        fullResolutionTask?.cancel()
        slowTask?.cancel()
    }

    /// Height divided by width, or a default for unknown pages.
    var heightRatio: CGFloat {
        page.heightRatio(region) ?? ReaderPage.defaultHeightRatio
    }

    /// The distance from the middle of the page to the middle of its visible part.
    var visibleMiddleOffset: CGFloat = 0 {
        didSet { if visibleMiddleOffset != oldValue, !hasImage { setNeedsLayout() } }
    }

    var isMagnified: Bool {
        get { imageView.isMagnified }
        set { imageView.isMagnified = newValue }
    }
    /// Loads the page in full resolution when it is zoomed in, and drops that again when it isn't.
    func zoomChanged(to zoom: CGFloat) {
        imageView.zoom = zoom
        guard let decodedPage, decodedPage.isReduced else { return }
        if bounds.width * zoom * traitCollection.displayScale > decodedPage.size.width * 1.1 {
            fullResolutionTask = fullResolutionTask ?? Task { [weak self, page, region, model] in
                guard let fullPage = await model.loader.fullResolutionPage(page, model.renderOptions(page, region), sharperThan: decodedPage), !Task.isCancelled else { return }
                self?.imageView.show(fullPage)
            }
        } else if let fullResolutionTask {
            fullResolutionTask.cancel()
            self.fullResolutionTask = nil
            imageView.show(decodedPage)
        }
    }

    private func show(_ decodedPage: DecodedPage) {
        self.decodedPage = decodedPage
        imageView.show(decodedPage)
        (page.isLoaded, hasImage) = (true, true)
        refresh()
        model.updatePaperColor(page)
    }

    /// Updates the progress, the error and what the page is waiting for.
    func refresh() {
        if error != page.error || hasImage {
            error = hasImage ? nil : page.error
            retryButton?.removeFromSuperview()
            retryButton = error.map(makeRetryButton)
            retryButton.map(addSubview)
            offerOtherSources()
            setNeedsLayout()
        }
        numberLabel.isHidden = hasImage || error != nil
        // parity: reader.waiting
        stageLabel.isHidden = numberLabel.isHidden || !isWaiting
        let stage = stageLabel.isHidden ? nil : page.stage.label()
        if stageLabel.text != stage {
            stageLabel.text = stage
            accessibilityValue = stage
            setNeedsLayout()
        }
        // Before the first bytes arrive, only a spinner is shown.
        ring.progress = hasImage || error != nil ? 0 : page.progress
        if hasImage || error != nil || page.progress > 0 { spinner.stopAnimating() } else { spinner.startAnimating() }
    }

    private func load() {
        refresh()
        // parity: reader.other-source
        slowTask = Task { [weak self] in
            guard (try? await Task.sleep(for: .seconds(secondsUntilLoadText()))) != nil else { return }
            self?.isWaiting = true
            self?.refresh()
            guard (try? await Task.sleep(for: .seconds(20 - secondsUntilLoadText()))) != nil, let self, !hasImage else { return }
            isSlow = true
            offerOtherSources()
        }
        loadTask = Task { [weak self, page, region, model] in
            while !Task.isCancelled {
                if let decodedPage = try? await model.loader.decodedPage(page, model.renderOptions(page, region)) {
                    guard let self, !Task.isCancelled else { return }
                    show(decodedPage)
                    onSettled?()
                    return
                }
                // Canceled in favor of a more important page.
                if self == nil { return }
                try? await Task.sleep(for: .seconds(0.3))
            }
        }
    }

    private func makeRetryButton(_ error: CoreError) -> UIButton {
        var config = UIButton.Configuration.gray()
        config.title = error.check == nil ? T.reader.loadPageAgain(number: page.index + 1) : T.common.openCheck
        config.subtitle = error.short
        config.titleAlignment = .center
        config.image = UIImage(systemName: "arrow.clockwise")
        config.imagePadding = 8
        config.cornerStyle = .large
        config.contentInsets = NSDirectionalEdgeInsets(top: 12, leading: 16, bottom: 12, trailing: 16)
        return UIButton(configuration: config, primaryAction: UIAction { [weak self] _ in
            Task {
                await SiteCheck.shared.open(error.check)
                guard let self else { return }
                // parity: downloads.missing-pages
                // Pages that a download lacks can only come from its source.
                if !self.page.isFromSource { self.model.reopen() } else { self.model.loader.retryAll() }
            }
        })
    }

    /// Offers the other sources if this one fails or is slow.
    private func offerOtherSources() {
        sourceButton?.removeFromSuperview()
        sourceButton = nil
        let links = !hasImage && (error.map { describeError(error: $0).isSourceProblem } ?? isSlow) ? model.otherSources(than: page) : []
        isAccessibilityElement = retryButton == nil && links.isEmpty
        guard !links.isEmpty else { return }
        var config = UIButton.Configuration.gray()
        config.title = T.reader.tryAnotherSource
        config.cornerStyle = .capsule
        config.buttonSize = .small
        let button = UIButton(configuration: config)
        button.menu = UIMenu(children: links.map { link in UIAction(title: link.sourceName) { [model] _ in model.switchSource(to: link) } })
        button.showsMenuAsPrimaryAction = true
        addSubview(button)
        sourceButton = button
        setNeedsLayout()
    }

    /// Turns pages with the three finger swipe of VoiceOver. A long strip scrolls by itself.
    override func accessibilityScroll(_ direction: UIAccessibilityScrollDirection) -> Bool {
        if model.mode.isLongStrip() { return super.accessibilityScroll(direction) }
        let isMirrored = model.mode == .rightToLeft
        switch direction {
        case .left: model.turn(isMirrored ? -1 : 1)
        case .right: model.turn(isMirrored ? 1 : -1)
        case .up, .next: model.turn(1)
        case .down, .previous: model.turn(-1)
        @unknown default: return false
        }
        // VoiceOver looks for the new page then, and says which one it is.
        UIAccessibility.post(notification: .pageScrolled, argument: model.isAtTransition ? nil : T.reader.page(number: model.page + 1))
        return true
    }

    /// A double tap of VoiceOver. As a touch it would land in the middle of the page, which can be off the screen or a zone that turns pages.
    override func accessibilityActivate() -> Bool {
        model.perform(.toggleControls)
        return true
    }

    override func willMove(toSuperview newSuperview: UIView?) {
        super.willMove(toSuperview: newSuperview)
        guard newSuperview == nil else { return }
        loadTask?.cancel()
        fullResolutionTask?.cancel()
        slowTask?.cancel()
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        imageView.frame = bounds
        spinner.center = CGPoint(x: bounds.midX, y: bounds.midY + visibleMiddleOffset)
        if let retryButton {
            // The height depends on the line breaks, so the width comes first.
            let width = min(retryButton.systemLayoutSizeFitting(UIView.layoutFittingCompressedSize).width, bounds.width - 48)
            let fittingSize = CGSize(width: width, height: UIView.layoutFittingCompressedSize.height)
            retryButton.bounds.size = retryButton.systemLayoutSizeFitting(fittingSize, withHorizontalFittingPriority: .required, verticalFittingPriority: .fittingSizeLevel)
        }
        ring.center = spinner.center
        numberLabel.center = CGPoint(x: spinner.center.x, y: spinner.center.y - 44)
        retryButton?.center = spinner.center
        stageLabel.bounds.size = stageLabel.sizeThatFits(CGSize(width: max(bounds.width - 48, 0), height: .greatestFiniteMagnitude))
        stageLabel.center = CGPoint(x: spinner.center.x, y: ring.frame.maxY + 14 + stageLabel.bounds.midY)
        guard let sourceButton else { return }
        sourceButton.sizeToFit()
        sourceButton.center = CGPoint(x: bounds.midX, y: (retryButton ?? (stageLabel.isHidden ? ring : stageLabel)).frame.maxY + 16 + sourceButton.bounds.midY)
    }
}

/// A ring that fills with the loading progress.
// parity: reader.loading-ring
private final class LoadingRing: UIView {
    private let (trackLayer, progressLayer) = (CAShapeLayer(), CAShapeLayer())
    /// The progress from 0 to 1. The ring is hidden at 0.
    var progress = 0.0 {
        didSet {
            isHidden = progress <= 0
            progressLayer.strokeEnd = progress
        }
    }

    init() {
        super.init(frame: CGRect(x: 0, y: 0, width: 34, height: 34))
        isHidden = true
        isUserInteractionEnabled = false
        for layer in [trackLayer, progressLayer] {
            layer.path = UIBezierPath(arcCenter: CGPoint(x: 17, y: 17), radius: 15, startAngle: -.pi / 2, endAngle: .pi * 1.5, clockwise: true).cgPath
            (layer.fillColor, layer.lineWidth, layer.lineCap) = (nil, 3, .round)
            self.layer.addSublayer(layer)
        }
        // Visible on black and on white.
        trackLayer.strokeColor = UIColor.gray.withAlphaComponent(0.3).cgColor
        progressLayer.strokeColor = UIColor.gray.cgColor
        progressLayer.strokeEnd = 0
    }
    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }
}
