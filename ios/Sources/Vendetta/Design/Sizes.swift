import SwiftUI

/// From spec/design.json. Android has the same, and scripts/parity.ts compares them.
enum Sizes {
    /// Left and right of everything on a screen.
    static let margin: CGFloat = 16
    static let sectionGap: CGFloat = 28
    /// The cover in a row, and the larger one on the home page and in rows that also describe the series.
    static let cover: CGFloat = 64
    static let card: CGFloat = 112
    static let gridMinimum: CGFloat = 104
    /// Between covers, and between a cover and its text.
    static let gap: CGFloat = 12
    /// Above and below a row.
    static let row: CGFloat = 10
    static let lines: CGFloat = 4
    static let chip: CGFloat = 34
    static let chipGap: CGFloat = 8
    /// The colored square behind a symbol.
    static let tile: CGFloat = 29
    /// The widest that lines of text and forms get, on an iPad.
    static let readable: CGFloat = 640
    /// From this on, a second row of a list stands beside the first.
    static let rowMinimum: CGFloat = 380

    static let rowPadding = EdgeInsets(top: row, leading: margin, bottom: row, trailing: margin)
    /// Where a row's text starts, and with it the line below.
    static func text(_ cover: CGFloat = cover) -> CGFloat { margin + cover + gap }
}
