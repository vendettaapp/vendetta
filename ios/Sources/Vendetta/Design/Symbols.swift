import Foundation
import VendettaCore

/// SF Symbols for the icon names in the plugin SDK.
func symbol(_ name: String?) -> String? {
    guard let name else { return nil }
    return [
        "home": "house", "clock": "clock", "star": "star.fill", "heart": "heart.fill", "bookmark": "bookmark.fill",
        "trophy": "trophy.fill", "book": "book.fill", "link": "link", "share": "square.and.arrow.up", "globe": "globe",
        "flame": "flame.fill", "sparkles": "sparkles", "calendar": "calendar", "person": "person.fill",
        "chat": "bubble.fill", "list": "list.bullet", "play": "play.fill", "check": "checkmark",
        "warning": "exclamationmark.triangle.fill", "search": "magnifyingglass", "chart": "chart.bar.fill", "thumbsUp": "hand.thumbsup.fill",
        "compass": "safari", "crown": "crown.fill", "pause": "pause.fill", "seal": "checkmark.seal.fill", "pencil": "pencil", "shuffle": "shuffle",
        "info": "info.circle", "stack": "square.stack", "news": "newspaper", "up": "arrow.up", "down": "arrow.down", "grid": "square.grid.2x2",
        "scale": "scalemass.fill", "library": "books.vertical", "history": "clock.arrow.circlepath", "download": "arrow.down.circle", "folder": "folder.fill",
    ][name]
}

extension Publication {
    var symbol: String {
        switch self {
        case .releasing: "play.fill"
        case .completed: "checkmark"
        case .hiatus: "pause.fill"
        case .cancelled: "xmark"
        case .upcoming: "clock"
        }
    }
}
