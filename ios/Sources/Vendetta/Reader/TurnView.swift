import SwiftUI
import UIKit
import VendettaCore

/// What stands between two chapters, inside UIKit's scroll views.
final class TurnView: UIView {
    private let host: UIHostingController<TurnCard>

    init(_ turn: ReaderTurn, model: ReaderModel) {
        host = UIHostingController(rootView: TurnCard(model: model, turn: turn))
        super.init(frame: .zero)
        host.view.backgroundColor = .clear
        host.safeAreaRegions = []
        addSubview(host.view)
    }
    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }
    override func layoutSubviews() {
        super.layoutSubviews()
        host.view.frame = bounds
    }
}
