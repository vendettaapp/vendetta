import SwiftUI
import VendettaCore

// parity: series.genre-color
struct GenreColorPicker: View {
    let tracker: String
    let genre: String
    @Environment(AppSettings.self) private var settings

    var body: some View {
        Picker(selection: Binding(get: { settings.genreColors[tracker]?[genre] ?? "" }, set: { new in
            withAnimation(.snappy) { settings.genreColors[tracker, default: [:]][genre] = new.isEmpty ? nil : new }
        })) {
            Text(T.genres.none).tag("")
            ForEach(genrePalette(), id: \.hex) { color in
                Label { Text(color.name) } icon: { swatch(color.hex) }.tag(color.hex)
            }
        } label: { Label(T.genres.colourOf(genre: genre), systemImage: "paintpalette") }
    }

    /// Menus only keep colours in pictures.
    private static var swatches: [String: Image] = [:]
    private func swatch(_ hex: String) -> Image {
        if let known = Self.swatches[hex] { return known }
        let size = CGSize(width: 18, height: 18)
        let picture = UIGraphicsImageRenderer(size: size).image { _ in
            UIColor(Color(hex: hex) ?? .gray).setFill()
            UIBezierPath(roundedRect: CGRect(origin: .zero, size: size), cornerRadius: 5).fill()
        }
        let swatch = Image(uiImage: picture.withRenderingMode(.alwaysOriginal))
        Self.swatches[hex] = swatch
        return swatch
    }
}

// parity: page.hide-genres
struct HideGenreButton: View {
    let tracker: String
    let genre: String
    @Environment(AppSettings.self) private var settings
    @Environment(AppModel.self) private var app

    var body: some View {
        let isHidden = settings.hiddenGenres[tracker]?.contains(genre) == true
        Button(isHidden ? T.genres.showSeries(genre: genre) : T.genres.hideSeries(genre: genre), systemImage: isHidden ? "eye" : "eye.slash") {
            settings.hiddenGenres[tracker, default: []].toggle(genre)
            app.hidingChanged()
        }
    }
}
