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
    /// Whether the app is locked, but the passcode was removed.
    private(set) var isUnprotected = false
    /// Above sheets and the reader, which a view in the app's own window couldn't cover.
    @ObservationIgnored private var window: UIWindow?
    /// When the app was left. The clock on the wall could be turned back.
    @ObservationIgnored private var leftAt: ContinuousClock.Instant?
    @ObservationIgnored private var phase = ScenePhase.active

    private var settings: AppSettings { .shared }

    /// What the device can ask for, by name.
    static var authenticationName: String {
        let context = LAContext()
        guard context.canEvaluatePolicy(.deviceOwnerAuthenticationWithBiometrics, error: nil) else { return T.lock.passcode }
        return switch context.biometryType {
        case .faceID: T.lock.faceId
        case .touchID: T.lock.touchId
        default: T.lock.passcode
        }
    }

    static var hasPasscode: Bool {
        var error: NSError?
        return LAContext().canEvaluatePolicy(.deviceOwnerAuthentication, error: &error) || error?.code != LAError.passcodeNotSet.rawValue
    }

    /// Before anything can open.
    func start() { if settings.usesAppLock { isLocked = true } }
    func appeared() {
        guard isLocked else { return }
        showWindow()
        Task { await unlock() }
    }

    /// Waits until the app is open. What was asked for from outside it doesn't start behind the lock, and may arrive before
    /// it's known whether the user was away for too long.
    func waitUntilUnlocked() async { while isBlocked { await withCheckedContinuation { unlockWaiters.append($0) } } }
    private var isBlocked: Bool { isLocked || leftAt != nil }
    @ObservationIgnored private var unlockWaiters: [CheckedContinuation<Void, Never>] = []
    private func resumeWaiters() {
        guard !isBlocked else { return }
        unlockWaiters.forEach { $0.resume() }
        unlockWaiters = []
    }

    func scenePhaseChanged(to phase: ScenePhase) {
        self.phase = phase
        // Asking for a face also makes the app inactive for a moment. Leaving it while it asks still counts.
        if isAsking, phase != .background { return }
        switch phase {
        case .background:
            leftAt = leftAt ?? .now
            if settings.usesAppLock, settings.lockDelay == 0 { isLocked = true }
            if settings.usesAppLock || settings.hidesInAppSwitcher { showWindow() }
        case .inactive:
            if settings.hidesInAppSwitcher { showWindow() }
        case .active:
            if settings.usesAppLock, let leftAt, leftAt.duration(to: .now) >= .seconds(settings.lockDelay) { isLocked = true }
            leftAt = nil
            if isLocked {
                showWindow()
                Task { await unlock() }
            } else {
                hideWindow()
                resumeWaiters()
            }
        @unknown default: break
        }
    }

    func unlock() async {
        guard isLocked, !isAsking else { return }
        // The view then says so. The user can change it in the system settings and come back.
        isUnprotected = !Self.hasPasscode
        if !isUnprotected, await authenticate(T.lock.unlockVendetta) { open() }
    }
    func openWithoutPasscode() { if !Self.hasPasscode { open() } }
    private func open() {
        isLocked = false
        if phase == .active || !settings.hidesInAppSwitcher { hideWindow() }
        resumeWaiters()
    }

    /// Whether something can be locked. If not, says why.
    func canLock() -> Bool {
        if Self.hasPasscode { return true }
        Task { await sayPasscodeIsMissing(T.lock.needsDeviceLock, mayContinue: false) }
        return false
    }
    /// Returns whether the user continues anyway.
    @discardableResult private func sayPasscodeIsMissing(_ text: String, mayContinue: Bool) async -> Bool {
        // The menu or question that this came from has to be gone.
        try? await Task.sleep(for: .seconds(0.4))
        guard let top = UIApplication.shared.topScreen, !(top is UIAlertController) else { return false }
        return await withCheckedContinuation { answer in
            let alert = UIAlertController(title: T.lock.noPasscode, message: text, preferredStyle: .alert)
            alert.addAction(UIAlertAction(title: mayContinue ? T.common.cancel : T.common.ok, style: .cancel) { _ in answer.resume(returning: false) })
            if mayContinue { alert.addAction(UIAlertAction(title: T.lock.continueAnyway, style: .default) { _ in answer.resume(returning: true) }) }
            top.present(alert, animated: true)
        }
    }

    /// Asks for the device's passcode, face or fingerprint. If the passcode was removed, says that nothing is protected, and lets the user decide.
    /// Asks again if the user left meanwhile.
    func authenticate(_ reason: String) async -> Bool {
        guard Self.hasPasscode else { return await sayPasscodeIsMissing(T.lock.nothingIsProtected, mayContinue: true) }
        let context = LAContext()
        guard context.canEvaluatePolicy(.deviceOwnerAuthentication, error: nil) else { return false }
        isAsking = true
        let isOwner = (try? await context.evaluatePolicy(.deviceOwnerAuthentication, localizedReason: reason)) ?? false
        // The app only becomes active again after this returns.
        try? await Task.sleep(for: .milliseconds(400))
        isAsking = false
        let wasAway = leftAt != nil
        // What happened while it asked.
        if wasAway || phase != .active { scenePhaseChanged(to: phase) }
        return isOwner && !wasAway
    }

    private func showWindow() {
        guard window == nil, let scene = UIApplication.shared.connectedScenes.compactMap({ $0 as? UIWindowScene }).first else { return }
        let window = UIWindow(windowScene: scene)
        window.windowLevel = .alert + 1
        window.rootViewController = UIHostingController(rootView: LockView(lock: self))
        window.isHidden = false
        self.window = window
    }
    private func hideWindow() {
        window?.isHidden = true
        window = nil
    }
}

private struct LockView: View {
    let lock: AppLock

    var body: some View {
        VStack(spacing: 20) {
            Image(systemName: lock.isLocked ? "lock.fill" : "books.vertical.fill").font(.system(size: 44)).muted()
            if lock.isLocked, lock.isUnprotected {
                VStack(spacing: 8) {
                    Text(T.lock.noPasscode).font(.headline)
                    Text(T.lock.nothingIsProtected).font(.subheadline).muted()
                }
                .multilineTextAlignment(.center).frame(maxWidth: 420).padding(.horizontal, 32)
                Button(T.lock.continueAnyway) { lock.openWithoutPasscode() }
                    .buttonStyle(.borderedProminent).buttonBorderShape(.capsule).controlSize(.large)
            } else if lock.isLocked, !lock.isAsking {
                Button(T.lock.unlock) { Task { await lock.unlock() } }
                    .buttonStyle(.borderedProminent).buttonBorderShape(.capsule).controlSize(.large)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(Color(.systemBackground))
    }
}
