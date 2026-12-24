import SwiftUI
import VendettaCore

/// A small coloured square for every genre that has a colour, always in the same corner of a cover.
// parity: page.genre-squares
struct GenreSquares: View {
    let genres: [String]
    /// As many as fit next to each other.
    var limit = 6
    @Environment(\.palette) private var palette

    var body: some View {
        let shown = palette.genres.isEmpty ? [] : genres.filter { palette.genres[$0] != nil }
        if !shown.isEmpty {
            HStack(spacing: 3) {
                ForEach(shown.prefix(limit), id: \.self) { GenreSquare(color: palette.genres[$0]!) }
            }
            .padding(5)
            .accessibilityHidden(true)
        }
    }
}

struct GenreSquare: View {
    let color: Color
    var size: CGFloat = 10

    var body: some View {
        RoundedRectangle(cornerRadius: size * 0.3, style: .continuous).fill(color)
            .overlay { RoundedRectangle(cornerRadius: size * 0.3, style: .continuous).strokeBorder(.black.opacity(0.35), lineWidth: 0.5) }
            .frame(width: size, height: size)
    }
}
