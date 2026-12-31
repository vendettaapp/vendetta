import UIKit
import VendettaCore

/// Shows below everything on the screen how many frames were drawn in the last second, and writes to the log where many were dropped. Only knows what the app itself is late for, not what the
/// system then needs to put it on the screen.
// parity: app.frames, settings.log-details
final class FrameMeter {
    static let shared = FrameMeter()
    private var link: CADisplayLink?
    private var window: UIWindow?
    private let label = UILabel()
    private var last: CFTimeInterval?
    private var waits: [Double] = []
    /// Until when the last drop stays, as nobody can read it in a second.
    private var staysUntil: CFTimeInterval = 0

    /// Whether it is on the screen, and not only in the log.
    private var isShown = false
    /// What was last touched, and when.
    private var lastTouch: (label: String?, time: CFTimeInterval)?

    func set(isShown: Bool, isLogged: Bool) {
        self.isShown = isShown
        if !isShown {
            window?.isHidden = true
            window = nil
        }
        if isLogged { TouchIndicators.listen() }
        guard isShown || isLogged else {
            link?.invalidate()
            link = nil
            return
        }
        guard link == nil else { return }
        startOver()
        let link = CADisplayLink(target: self, selector: #selector(drawn))
        // The fastest that the screen can do. Otherwise it would count what the system thinks is enough.
        let fastest = Float(UIScreen.main.maximumFramesPerSecond)
        link.preferredFrameRateRange = CAFrameRateRange(minimum: min(80, fastest), maximum: fastest, preferred: fastest)
        link.add(to: .main, forMode: .common)
        self.link = link
    }

    private init() {
        label.font = .monospacedDigitSystemFont(ofSize: 11, weight: .semibold)
        label.textAlignment = .center
        label.textColor = .white
        label.layer.cornerRadius = 8
        label.clipsToBounds = true
        // Nothing is drawn while the app is away.
        NotificationCenter.default.addObserver(forName: UIApplication.didBecomeActiveNotification, object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated { self?.startOver() }
        }
    }
    private func startOver() { (last, waits) = (nil, []) }

    @objc private func drawn(_ link: CADisplayLink) {
        guard UIApplication.shared.applicationState == .active else { return startOver() }
        if let last { waits.append((link.timestamp - last) * 1000) }
        last = link.timestamp
        guard waits.reduce(0, +) >= 1000 else { return }
        let report = reportFrames(waits: waits)
        waits = []
        if let message = report.logMessage { log(message, at: link.timestamp) }
        guard isShown else { return }
        if report.isSlow { staysUntil = link.timestamp + 3 } else if link.timestamp < staysUntil { return }
        show(report)
    }

    func touched(_ event: UIEvent) {
        guard link != nil, event.type == .touches, let touch = event.allTouches?.first else { return }
        let label = touch.phase == .began ? TouchLog.label(touch.view) : lastTouch?.label
        lastTouch = (label, touch.timestamp)
    }

    /// With where the user was and what they did, as far as the app knows.
    private func log(_ message: String, at time: CFTimeInterval) {
        var (facts, details): ([String], [String]) = ([], [])
        if let reader = AppModel.shared?.reader {
            facts.append("in the reader on page \(reader.page + 1), \(reader.mode)")
        } else if let screen = TouchLog.screen {
            details.append("screen “\(screen)”")
        }
        if UIApplication.shared.topScreen?.presentingViewController != nil { facts.append("a sheet is open") }
        if let scrolled = UIApplication.shared.topScreen?.view.scrolled { facts.append(scrolled.isTracking ? "a finger scrolls" : "the page scrolls on") }
        if let (label, touchedAt) = lastTouch, time - touchedAt < 10 {
            facts.append(String(format: "last touch %.1f s before", max(time - touchedAt, 0)))
            if let label { details.append("touched “\(label)”") }
        }
        facts.append("\(os_proc_available_memory() / 1_000_000) MB of memory left")
        if ProcessInfo.processInfo.isLowPowerModeEnabled { facts.append("Low Power Mode") }
        switch ProcessInfo.processInfo.thermalState {
        case .serious, .critical: facts.append("the device is hot")
        default: break
        }
        writeLogDetail(option: .frames, area: .app, message: "\(message). \(facts.joined(separator: ", "))", privateDetails: details.isEmpty ? nil : ", " + details.joined(separator: ", ")) // not translated
    }

    private func show(_ report: FrameReport) {
        guard let scene = UIApplication.shared.connectedScenes.compactMap({ $0 as? UIWindowScene }).first(where: { $0.activationState == .foregroundActive }) else { return }
        if window?.windowScene !== scene {
            window?.isHidden = true
            let window = UIWindow(windowScene: scene)
            window.windowLevel = UIWindow.Level(20_000_001)
            window.isUserInteractionEnabled = false
            window.accessibilityElementsHidden = true
            window.addSubview(label)
            window.isHidden = false
            self.window = window
        }
        label.text = report.text
        label.backgroundColor = report.isSlow ? .systemRed : UIColor(white: 0, alpha: 0.7)
        let (screen, width) = (scene.coordinateSpace.bounds, label.intrinsicContentSize.width + 14)
        // In the line below the tabs, where nothing else is.
        window?.frame = CGRect(x: (screen.width - width) / 2, y: screen.height - 19, width: width, height: 16)
        label.frame = window?.bounds ?? .zero
    }
}

private extension UIView {
    /// The list in it that moves right now.
    var scrolled: UIScrollView? {
        if let list = self as? UIScrollView, list.isTracking || list.isDecelerating { return list }
        return subviews.lazy.compactMap(\.scrolled).first
    }
}
