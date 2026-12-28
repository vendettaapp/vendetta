import SwiftUI
import UIKit
import VendettaCore

/// Hosts a TransitionCard in the UIKit scroll views.
final class TransitionView: UIView {
    private let host: UIHostingController<TransitionCard>

    init(_ transition: ReaderTransition, model: ReaderModel) {
        host = UIHostingController(rootView: TransitionCard(model: model, transition: transition))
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
