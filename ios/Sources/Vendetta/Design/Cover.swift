import SwiftUI
import VendettaCore

/// Every cover in the app, so that they all have one shape.
struct Cover: View {
    let url: String?
    /// Nil fills the column of a grid.
    var width: CGFloat?
    /// Inside a box that is cut to shape itself.
    var isUnclipped = false
    /// The same one from where the user came from.
    var placeholder: String?
    /// Only for lists: on its own page, a series shows its cover as it is.
    var isMature = false
    @Environment(\.palette) private var palette

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: isUnclipped ? 0 : palette.cornerRadius, style: .continuous)
        RemoteImage(url, size: (width ?? 160) / palette.coverAspect, placeholder: placeholder, isMature: isMature)
            .aspectRatio(palette.coverAspect, contentMode: .fit)
            .frame(width: width)
            .clipShape(shape)
            .overlay { if !isUnclipped { shape.strokeBorder(.primary.opacity(0.08), lineWidth: 0.5) } }
    }
}

/// What stands below a cover.
struct CoverText: View {
    let title: String
    let subtitle: String?
    /// Two for a reason such as "Because you read…", whose end names the series.
    var subtitleLines = 1
    /// Always takes two lines.
    var isEven = false
    @Environment(\.palette) private var palette

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(title).font(.footnote.weight(.semibold)).foregroundStyle(palette.text).lineLimit(2, reservesSpace: isEven)
            if let subtitle { Text(subtitle).font(.caption).foregroundStyle(palette.muted).lineLimit(subtitleLines, reservesSpace: isEven) }
        }
        .multilineTextAlignment(.leading)
    }
}

/// A box whose sides lean to the right.
nonisolated struct Slanted: Shape {
    let slant: CGFloat
    func path(in rect: CGRect) -> Path {
        Path { p in
            p.move(to: CGPoint(x: rect.minX + slant, y: rect.minY))
            p.addLine(to: CGPoint(x: rect.maxX, y: rect.minY))
            p.addLine(to: CGPoint(x: rect.maxX - slant, y: rect.maxY))
            p.addLine(to: CGPoint(x: rect.minX, y: rect.maxY))
            p.closeSubpath()
        }
    }
}
