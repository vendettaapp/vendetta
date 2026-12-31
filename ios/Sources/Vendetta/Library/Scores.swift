import SwiftUI
import VendettaCore

func score(_ value: Double) -> String { value.formatted(.number.precision(.fractionLength(0...1)).locale(Texts.locale)) }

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
        let name = switch self {
        case .reading, .rereading: "reading"
        case .completed: "completed"
        case .onHold: "onHold"
        case .dropped: "dropped"
        case .planned: "planned"
        }
        return palette.colorNamed(name) ?? palette.link
    }
}
