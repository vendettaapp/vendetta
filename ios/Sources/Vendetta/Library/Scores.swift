import SwiftUI
import VendettaCore

func score(_ value: Double) -> String { value.formatted(.number.precision(.fractionLength(0...1)).locale(Texts.locale)) }

extension ScoreScale {
    /// Highest first, with `current` in its place even when it is off the scale.
    func options(including current: Double?) -> [Double] {
        var all = Array(stride(from: min, through: max, by: step))
        if let current, !all.contains(current) { all.append(current) }
        return all.sorted(by: >)
    }
}

extension TrackingStatus {
    var symbol: String {
        switch self {
        case .reading: "book.fill"
        case .rereading: "arrow.2.circlepath"
        case .completed: "checkmark"
        case .onHold: "pause.fill"
        case .dropped: "xmark"
        case .planned: "bookmark.fill"
        }
    }
    func color(_ palette: Palette) -> Color {
        switch self {
        case .reading, .rereading: palette.named("reading") ?? palette.link
        case .completed: palette.named("completed") ?? palette.named("positive") ?? .green
        case .onHold: palette.named("onHold") ?? palette.star
        case .dropped: palette.named("dropped") ?? palette.named("destructive") ?? .red
        case .planned: palette.named("planned") ?? palette.muted
        }
    }
}
