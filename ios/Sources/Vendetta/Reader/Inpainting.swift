import CoreML
import UIKit
import VendettaCore

/// Fills hidden parts in drawings with a neural network. The model is an optional download, and inpainting is on as long as its file exists.
// parity: reader.repaint
@Observable
final class Inpainting {
    static let shared = Inpainting()
    enum State: Equatable {
        case off, ready
        /// The progress of the download, from 0 to 1.
        case loading(Double)
    }
    private(set) var state = State.off
    @ObservationIgnored private var switchTask: Task<Void, Never>?

    nonisolated fileprivate static let folder = URL.applicationSupportDirectory.appending(path: "Painter")
    nonisolated static let model = folder.appending(path: "painter.mlmodelc")
    static var isReady: Bool { shared.state == .ready }

    private init() {
        if FileManager.default.fileExists(atPath: Self.model.path) { state = .ready }
        NotificationCenter.default.addObserver(forName: UIApplication.didReceiveMemoryWarningNotification, object: nil, queue: nil) { _ in
            Task { await InpaintingWorker.shared.unload() }
        }
    }

    func setEnabled(_ isOn: Bool) {
        let previous = switchTask
        previous?.cancel()
        state = isOn ? .loading(0) : .off
        switchTask = Task {
            // Waits for the previous task. Otherwise it could delete the new model, or restore a deleted one.
            await previous?.value
            await InpaintingWorker.shared.remove()
            guard isOn, !Task.isCancelled else { return }
            do {
                try await Self.load { progress in
                    // The progress is reported far more often than the bar can show it.
                    Task { @MainActor in if case .loading(let current) = self.state, progress > current + 0.01 { self.state = .loading(progress) } }
                }
                try Task.checkCancellation()
                state = .ready
            } catch {
                guard !Task.isCancelled else { return }
                state = .off
                error.core.tell()
            }
        }
    }

    @concurrent
    nonisolated private static func load(_ progress: @escaping @Sendable (Double) -> Void) async throws {
        guard let url = URL(string: inpaintingModel().url) else { throw URLError(.badURL) }
        let files = FileManager.default
        let temporaryFolder = files.temporaryDirectory.appending(path: UUID().uuidString)
        defer { try? files.removeItem(at: temporaryFolder) }
        try files.createDirectory(at: temporaryFolder, withIntermediateDirectories: true)
        let archive = temporaryFolder.appending(path: "painter.zip")
        try await URLSession.shared.load(URLRequest(url: url), to: archive, progress: progress)
        guard isInpaintingModel(path: archive.path) else { throw URLError(.cannotDecodeContentData) }
        try unpackInpaintingModel(path: archive.path, folder: temporaryFolder.path)
        let compiledModel = try await MLModel.compileModel(at: temporaryFolder.appending(path: "painter.mlpackage"))
        defer { try? files.removeItem(at: compiledModel) }
        try Task.checkCancellation()
        try files.createDirectory(at: folder, withIntermediateDirectories: true)
        // The model can be downloaded again.
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        var folder = folder
        try? folder.setResourceValues(values)
        try files.moveItem(at: compiledModel, to: model)
    }
}

/// The part of an image that the network needs. The rest can leave the memory while it runs.
nonisolated struct InpaintingInput: Sendable {
    /// The side of the square input of the network.
    static let size = 512
    /// The area to fill, in pixels of the image.
    let area: PixelRect
    fileprivate let pixels, small: Data
    fileprivate let width, height: Int
    /// The position of `area` in the input.
    fileprivate let areaInWindow: PixelRect

    init?(_ image: CGImage, _ area: PixelRect) {
        let window = inpaintingWindow(area: area, width: UInt32(image.width), height: UInt32(image.height), square: true)
        let windowRect = CGRect(x: Int(window.x), y: Int(window.y), width: Int(window.width), height: Int(window.height))
        guard let cropped = image.cropping(to: windowRect), let pixels = Self.pixels(cropped, cropped.width, cropped.height), let small = Self.pixels(cropped, Self.size, Self.size) else { return nil }
        (self.area, self.pixels, self.small, width, height) = (area, pixels, small, cropped.width, cropped.height)
        areaInWindow = PixelRect(x: area.x - window.x, y: area.y - window.y, width: area.width, height: area.height)
    }

    /// The filled `area`, from the output of the network for `small`.
    fileprivate func filledArea(_ output: Data) -> CGImage? {
        guard let new = Self.image(output, Self.size, Self.size).flatMap({ Self.pixels($0, width, height) }) else { return nil }
        return Self.image(blendInpainted(pixels: pixels, inpainted: new, width: UInt32(width), inside: areaInWindow), width, height)?
            .cropping(to: CGRect(x: Int(areaInWindow.x), y: Int(areaInWindow.y), width: Int(areaInWindow.width), height: Int(areaInWindow.height)))
    }

    private static func pixels(_ image: CGImage, _ width: Int, _ height: Int) -> Data? {
        guard let context = PageCleaner.whiteContext(width, height), let data = context.data else { return nil }
        context.interpolationQuality = .high
        context.draw(image, in: CGRect(x: 0, y: 0, width: width, height: height))
        return Data(bytes: data, count: width * height * 4)
    }
    private static func image(_ pixels: Data, _ width: Int, _ height: Int) -> CGImage? {
        guard let context = PageCleaner.whiteContext(width, height), let data = context.data else { return nil }
        pixels.withUnsafeBytes { if let from = $0.baseAddress { data.copyMemory(from: from, byteCount: min($0.count, width * height * 4)) } }
        return context.makeImage()
    }
}

/// Runs the network, one input at a time. The model takes 300 MB of memory, so it is unloaded when it isn't used for a while.
actor InpaintingWorker {
    static let shared = InpaintingWorker()
    private var model: MLModel?
    private var unloadTask: Task<Void, Never>?

    func unload() { model = nil }
    /// Part of the actor, so that it never runs during inpainting.
    func remove() {
        unload()
        try? FileManager.default.removeItem(at: Inpainting.folder)
    }

    /// The filled area, or nil if it failed.
    func inpaint(_ input: InpaintingInput) -> CGImage? { predict(input).flatMap(input.filledArea) }

    private func predict(_ input: InpaintingInput) -> Data? {
        let (pixels, areaInWindow, size) = (input.small, input.areaInWindow, InpaintingInput.size)
        let pixelCount = size * size
        func scaledRange(_ start: UInt32, _ length: UInt32, _ full: Int) -> Range<Int> {
            let scale = Double(size) / Double(max(full, 1))
            return Int(Double(start) * scale)..<min(Int((Double(start + length) * scale).rounded(.up)), size)
        }
        let (columns, rows) = (scaledRange(areaInWindow.x, areaInWindow.width, input.width), scaledRange(areaInWindow.y, areaInWindow.height, input.height))
        let mask = MLShapedArray<Float>(unsafeUninitializedShape: [1, 1, size, size]) { to, _ in
            for i in 0..<pixelCount { to.initializeElement(at: i, to: columns.contains(i % size) && rows.contains(i / size) ? 1 : 0) }
        }
        let image = pixels.withUnsafeBytes { from in
            MLShapedArray<Float>(unsafeUninitializedShape: [1, 3, size, size]) { to, _ in
                for i in 0..<pixelCount * 3 { to.initializeElement(at: i, to: Float(from[i % pixelCount * 4 + i / pixelCount]) / 255) }
            }
        }
        guard let input = try? MLDictionaryFeatureProvider(dictionary: ["image": MLMultiArray(image), "mask": MLMultiArray(mask)]) else { return nil }
        // The GPU is fastest, but apps in the background can't use it.
        for units in [MLComputeUnits.cpuAndGPU, .cpuOnly] {
            if model == nil {
                let configuration = MLModelConfiguration()
                configuration.computeUnits = units
                model = try? MLModel(contentsOf: Inpainting.model, configuration: configuration)
            }
            let prediction = try? model?.prediction(from: input).featureValue(for: "output")?.multiArrayValue
            // The GPU has a lower precision and can return NaN.
            if let values = prediction.map({ MLShapedArray<Float>(converting: $0).scalars }), values.allSatisfy(\.isFinite) {
                unloadLater()
                var out = Data(repeating: 255, count: pixelCount * 4)
                out.withUnsafeMutableBytes { to in
                    for i in 0..<pixelCount { for c in 0..<3 { to[i * 4 + c] = UInt8((min(max(values[c * pixelCount + i], 0), 1) * 255).rounded()) } }
                }
                return out
            }
            model = nil
        }
        return nil
    }
    private func unloadLater() {
        unloadTask?.cancel()
        unloadTask = Task {
            try? await Task.sleep(for: .seconds(40))
            if !Task.isCancelled { unload() }
        }
    }
}
