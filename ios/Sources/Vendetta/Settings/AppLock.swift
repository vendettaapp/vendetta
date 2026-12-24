import LocalAuthentication
import Observation
import SwiftUI

/// Hides everything behind Face ID, Touch ID or the passcode.
// parity: app.lock
@Observable
final class AppLock {
    static let shared = AppLock()
    private(set) var isLocked = false
    private(set) var isAsking = false
    /// Above sheets and the reader, which a view in the app's own window couldn't cover.
    @ObservationIgnored private var window: UIWindow?
    /// When the app was left. The clock on the wall could be turned back.
    @ObservationIgnored private var left: ContinuousClock.Instant?
    @ObservationIgnored private var phase = ScenePhase.active

    private var settings: AppSettings { .shared }

    /// What the device can ask for, by name.
    static var method: String {
        let context = LAContext()
        guard context.canEvaluatePolicy(.deviceOwnerAuthenticationWithBiometrics, error: nil) else { return T.lock.passcode }
        return switch context.biometryType {
        case .faceID: T.lock.faceId
        case .touchID: T.lock.touchId
        default: T.lock.passcode
        }
    }

    func start() {
        guard settings.locks else { return }
        isLocked = true
        show()
        Task { await unlock() }
    }

    func changed(to phase: ScenePhase) {
        self.phase = phase
        // Asking for a face also makes the app inactive for a moment. Leaving it while it asks still counts.
        if isAsking, phase != .background { return }
        switch phase {
        case .background:
            left = left ?? .now
            if settings.locks, settings.lockDelay == 0 { isLocked = true }
            if settings.locks || settings.coversSwitcher { show() }
        case .inactive:
            if settings.coversSwitcher { show() }
        case .active:
            if settings.locks, let left, left.duration(to: .now) >= .seconds(settings.lockDelay) { isLocked = true }
            left = nil
            if isLocked {
                show()
                Task { await unlock() }
            } else {
                hide()
            }
        @unknown default: break
        }
    }

    func unlock() async {
        guard isLocked, !isAsking else { return }
        if await ask(T.lock.unlockVendetta) {
            isLocked = false
            if phase == .active || !settings.coversSwitcher { hide() }
        }
    }

    /// Whether the user is who the device belongs to. Without a passcode there is nothing to ask. Whoever left meanwhile is asked again.
    func ask(_ reason: String) async -> Bool {
        let context = LAContext()
        var error: NSError?
        guard context.canEvaluatePolicy(.deviceOwnerAuthentication, error: &error) else { return error?.code == LAError.passcodeNotSet.rawValue }
        isAsking = true
        let passed = (try? await context.evaluatePolicy(.deviceOwnerAuthentication, localizedReason: reason)) ?? false
        // The app only becomes active again after this returns.
        try? await Task.sleep(for: .milliseconds(400))
        isAsking = false
        let wasAway = left != nil
        // What happened while it asked.
        if wasAway || phase != .active { changed(to: phase) }
        return passed && !wasAway
    }

    private func show() {
        guard window == nil, let scene = UIApplication.shared.connectedScenes.compactMap({ $0 as? UIWindowScene }).first else { return }
        let window = UIWindow(windowScene: scene)
        window.windowLevel = .alert + 1
        window.rootViewController = UIHostingController(rootView: LockView(lock: self))
        window.isHidden = false
        self.window = window
    }
    private func hide() {
        window?.isHidden = true
        window = nil
    }
}

private struct LockView: View {
    let lock: AppLock

    var body: some View {
        VStack(spacing: 20) {
            Image(systemName: lock.isLocked ? "lock.fill" : "books.vertical.fill").font(.system(size: 44)).foregroundStyle(.secondary)
            if lock.isLocked, !lock.isAsking {
                Button(T.lock.unlock) { Task { await lock.unlock() } }
                    .buttonStyle(.borderedProminent).buttonBorderShape(.capsule).controlSize(.large)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(Color(.systemBackground))
    }
}
