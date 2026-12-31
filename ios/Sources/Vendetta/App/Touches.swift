import UIKit
import VendettaCore

/// A drop of glass under every finger, to show in screenshots and recordings what is touched. Above everything, also above sheets and the keyboard.
// parity: app.touches
final class TouchIndicators {
    static let shared = TouchIndicators()
    private static var isListening = false
    private var window: UIWindow?
    private let field = UIVisualEffectView()
    private var indicators: [ObjectIdentifier: TouchIndicator] = [:]

    var isOn = false {
        didSet {
            guard isOn != oldValue else { return }
            indicators.values.forEach { $0.fadeOut() }
            indicators = [:]
            window?.isHidden = true
            window = nil
            if isOn { Self.listen() }
        }
    }

    /// Gets all touches from now on. The log can have them as well.
    static func listen() {
        guard !isListening,
              let system = class_getInstanceMethod(UIApplication.self, #selector(UIApplication.sendEvent)),
              let own = class_getInstanceMethod(UIApplication.self, #selector(UIApplication.sendAndShow)) else { return }
        method_exchangeImplementations(system, own)
        isListening = true
    }

    private init() {
        // Drops that come close run into each other.
        if #available(iOS 26, *) {
            let effect = UIGlassContainerEffect()
            effect.spacing = 10
            field.effect = effect
        }
    }

    fileprivate func show(_ event: UIEvent) {
        guard isOn, event.type == .touches, let touches = event.allTouches else { return }
        for touch in touches {
            let id = ObjectIdentifier(touch)
            switch touch.phase {
            case .began:
                guard let scene = touch.window?.windowScene ?? window?.windowScene else { continue }
                indicators[id]?.fadeOut()
                let drop = TouchIndicator()
                place(over: scene)
                field.contentView.addSubview(drop)
                drop.center = touch.location(in: field)
                drop.appear()
                indicators[id] = drop
            case .moved, .stationary: indicators[id]?.center = touch.location(in: field)
            case .ended, .cancelled: indicators.removeValue(forKey: id)?.fadeOut()
            default: break
            }
        }
        // Whatever the system took away without a word.
        let known = Set(touches.map(ObjectIdentifier.init))
        for id in indicators.keys where !known.contains(id) { indicators.removeValue(forKey: id)?.fadeOut() }
    }

    private func place(over scene: UIWindowScene) {
        if window?.windowScene !== scene {
            window?.isHidden = true
            let window = UIWindow(windowScene: scene)
            window.windowLevel = UIWindow.Level(20_000_000)
            window.isUserInteractionEnabled = false
            window.backgroundColor = .clear
            window.accessibilityElementsHidden = true
            window.addSubview(field)
            window.isHidden = false
            self.window = window
        }
        // One that covers all of the screen would decide about the status bar, which the reader hides.
        window?.frame = scene.coordinateSpace.bounds.inset(by: UIEdgeInsets(top: 0, left: 0, bottom: 1, right: 0))
        field.frame = window?.bounds ?? .zero
    }
}

/// Writes down which screen is open and what is tapped there, if the user wants that in the log.
// parity: settings.log-details
final class TouchLog {
    static let shared = TouchLog()
    private var starts: [ObjectIdentifier: CGPoint] = [:]
    private var lastScreen = ""

    func add(_ event: UIEvent) {
        guard event.type == .touches, isRecording(option: .interface), let touches = event.allTouches else { return }
        for touch in touches {
            let (id, place) = (ObjectIdentifier(touch), touch.location(in: nil))
            switch touch.phase {
            case .began: starts[id] = place
            case .ended:
                guard let start = starts.removeValue(forKey: id), let window = touch.window else { continue }
                let isTap = hypot(place.x - start.x, place.y - start.y) < 12
                let area = "\(Int(place.x / max(window.bounds.width, 1) * 100))% from the left, \(Int(place.y / max(window.bounds.height, 1) * 100))% from the top"
                writeLogDetail(option: .interface, area: .app, message: "\(isTap ? "Tapped" : "Dragged to") \(area)", privateDetails: Self.label(touch.view).map { " “\($0)”" }) // not translated
                Task {
                    // A screen that it opens has appeared by then.
                    try? await Task.sleep(for: .seconds(0.7))
                    addScreen()
                }
            case .cancelled: starts[id] = nil
            default: break
            }
        }
    }
    /// What VoiceOver would say about it, which not all views know.
    static func label(_ view: UIView?) -> String? {
        var next = view
        while let view = next {
            if let label = view.accessibilityLabel, !label.isEmpty { return label }
            next = view.superview
        }
        return nil
    }
    /// The title of the screen that is open.
    static var screen: String? {
        guard var top = UIApplication.shared.topScreen else { return nil }
        while let inner = (top as? UINavigationController)?.topViewController ?? (top as? UITabBarController)?.selectedViewController ?? top.children.last { top = inner }
        let title = top.navigationItem.title ?? top.navigationController?.navigationBar.topItem?.title ?? ""
        return title.isEmpty ? nil : title
    }
    private func addScreen() {
        guard let title = Self.screen, title != lastScreen else { return }
        lastScreen = title
        writeLogDetail(option: .interface, area: .app, message: "Screen", privateDetails: " “\(title)”") // not translated
    }
}

private extension UIApplication {
    /// Stands in for `sendEvent`, which it calls by its own name because the two were exchanged.
    @objc func sendAndShow(_ event: UIEvent) {
        TouchIndicators.shared.show(event)
        TouchLog.shared.add(event)
        FrameMeter.shared.touched(event)
        sendAndShow(event)
    }
}

private final class TouchIndicator: UIVisualEffectView {
    private static let size: CGFloat = 54
    private static let small = CGAffineTransform(scaleX: 0.5, y: 0.5)
    private let start = Date.now
    /// Clear glass can't be seen on a white page. This can, and is lost on a dark one, where the glass shines.
    private let shade = Shade()

    private static var visualEffect: UIVisualEffect {
        guard #available(iOS 26, *) else { return UIBlurEffect(style: .systemUltraThinMaterial) }
        let glass = UIGlassEffect(style: .clear)
        glass.tintColor = UIColor(white: 0.55, alpha: 0.3)
        return glass
    }

    init() {
        super.init(effect: nil)
        bounds.size = CGSize(width: Self.size, height: Self.size)
        isUserInteractionEnabled = false
        shade.frame = bounds
        shade.alpha = 0
        contentView.addSubview(shade)
        if #available(iOS 26, *) {
            cornerConfiguration = .capsule()
        } else {
            layer.cornerRadius = Self.size / 2
            layer.borderWidth = 1
            layer.borderColor = UIColor(white: 1, alpha: 0.5).cgColor
            clipsToBounds = true
        }
    }
    required init?(coder: NSCoder) { nil }

    func appear() {
        transform = Self.small
        UIView.animate(withDuration: 0.3, delay: 0, usingSpringWithDamping: 0.6, initialSpringVelocity: 0, options: [.allowUserInteraction, .beginFromCurrentState]) {
            self.effect = Self.visualEffect
            self.shade.alpha = 1
            self.transform = .identity
        }
    }
    /// A quick tap is there to see for a moment, too.
    func fadeOut() {
        let wait = max(0, 0.18 + start.timeIntervalSinceNow)
        UIView.animate(withDuration: 0.22, delay: wait, options: [.allowUserInteraction, .beginFromCurrentState, .curveEaseOut]) {
            self.effect = nil
            self.shade.alpha = 0
            self.transform = Self.small
            if #unavailable(iOS 26) { self.layer.borderColor = UIColor.clear.cgColor }
        } completion: { _ in self.removeFromSuperview() }
    }
}

private final class Shade: UIView {
    override class var layerClass: AnyClass { CAGradientLayer.self }

    override init(frame: CGRect) {
        super.init(frame: frame)
        guard let layer = layer as? CAGradientLayer else { return }
        layer.type = .radial
        layer.colors = [0.06, 0.1, 0.26].map { UIColor(white: 0, alpha: $0).cgColor }
        layer.locations = [0, 0.7, 1]
        layer.startPoint = CGPoint(x: 0.5, y: 0.5)
        layer.endPoint = CGPoint(x: 1, y: 1)
        layer.masksToBounds = true
        layer.borderWidth = 1
        layer.borderColor = UIColor(white: 1, alpha: 0.4).cgColor
    }
    required init?(coder: NSCoder) { nil }

    override func layoutSubviews() {
        super.layoutSubviews()
        layer.cornerRadius = bounds.width / 2
    }
}
