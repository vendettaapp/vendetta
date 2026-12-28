import AVFoundation
import MediaPlayer
import SwiftUI
import VendettaCore

/// Turns pages with the volume keys. iOS doesn't report the keys, so this observes the volume and resets it.
// parity: reader.volume-keys
struct VolumeKeys: ViewModifier {
    let model: ReaderModel
    let isOn: Bool
    @Environment(\.scenePhase) private var phase

    func body(content: Content) -> some View {
        content.background { if isOn, phase == .active { VolumeWatcher(onPress: model.press).frame(width: 1, height: 1).accessibilityHidden(true) } }
    }
}

private struct VolumeWatcher: UIViewRepresentable {
    let onPress: (ReaderKey) -> Void
    func makeUIView(context: Context) -> VolumeView { VolumeView(onPress) }
    func updateUIView(_ view: VolumeView, context: Context) {}
    static func dismantleUIView(_ view: VolumeView, coordinator: ()) { view.stop() }
}

/// While an MPVolumeView is on the screen, the system doesn't show its volume indicator.
private final class VolumeView: MPVolumeView {
    private let onPress: (ReaderKey) -> Void
    private var observation: NSKeyValueObservation?
    /// The volume to restore after each press.
    private var restingVolume: Float = 0.5
    private var originalVolume: Float?
    private let session = AVAudioSession.sharedInstance()

    init(_ onPress: @escaping (ReaderKey) -> Void) {
        self.onPress = onPress
        super.init(frame: .zero)
        alpha = 0.01
        isUserInteractionEnabled = false
        // Doesn't stop other audio.
        try? session.setCategory(.ambient, options: .mixWithOthers)
        try? session.setActive(true)
        restingVolume = session.outputVolume
        observation = session.observe(\.outputVolume, options: .new) { [weak self] _, change in
            guard let volume = change.newValue else { return }
            Task { @MainActor in self?.volumeChanged(to: volume) }
        }
    }
    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        guard window != nil, originalVolume == nil, !session.isOtherAudioPlaying, restingVolume < 0.1 || restingVolume > 0.9 else { return }
        // At the lowest or highest volume, one of the keys wouldn't change anything.
        originalVolume = restingVolume
        restingVolume = min(max(restingVolume, 0.1), 0.9)
        set(restingVolume)
    }

    private func volumeChanged(to volume: Float) {
        guard observation != nil, abs(volume - restingVolume) > 0.001 else { return }
        // The keys control the music then.
        if session.isOtherAudioPlaying { return restingVolume = volume }
        let isUp = volume > restingVolume
        set(restingVolume)
        onPress(isUp ? .volumeUp : .volumeDown)
    }
    private func set(_ volume: Float) {
        // The slider is added a moment later.
        DispatchQueue.main.async { [weak self] in self?.subviews.compactMap { $0 as? UISlider }.first?.value = volume }
    }
    func stop() {
        observation = nil
        if let originalVolume { subviews.compactMap { $0 as? UISlider }.first?.value = originalVolume }
        try? session.setActive(false, options: .notifyOthersOnDeactivation)
    }
}
