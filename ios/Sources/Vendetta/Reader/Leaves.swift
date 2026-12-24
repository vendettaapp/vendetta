import Foundation
import VendettaCore

/// What fills the screen at once.
enum Leaf: Hashable {
    struct Piece: Hashable {
        let page: ReaderPage
        var part = LeafPart.whole
    }
    /// One page, half of one, or two next to each other in reading order.
    case pages([Piece])
    case turn(ReaderTurn)

    var pieces: [Piece] { if case .pages(let pieces) = self { pieces } else { [] } }
}

extension ReaderModel {
    func leaves(isLandscape: Bool) -> [Leaf] {
        var leaves = leadingTurn.map { [Leaf.turn($0)] } ?? []
        for chapter in opened where chapter.isReady {
            let shapes = chapter.pages.map { PageShape(shape: $0.shape.map(Double.init), standsAlone: alone.contains($0)) }
            leaves += arrangePages(pages: shapes, options: options, mode: mode, isLandscape: isLandscape).map { pieces in
                .pages(pieces.map { .init(page: chapter.pages[Int($0.page)], part: $0.part) })
            }
            if let turn = turn(after: chapter) { leaves.append(.turn(turn)) }
        }
        return leaves
    }
}
