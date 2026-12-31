import SwiftUI
import VendettaCore

/// Says why no notification came for a series.
struct NotificationStatusAlert: ViewModifier {
    @Binding var status: NotificationStatus?

    func body(content: Content) -> some View {
        content.alert(T.activity.why, isPresented: Binding(get: { status != nil }, set: { if !$0 { status = nil } }), presenting: status) { _ in
            Button(T.common.ok, role: .cancel) {}
        } message: { status in
            let checked = status.checkedAt.map { T.activity.updated(ago: Dates.age(Date(timeIntervalSince1970: TimeInterval($0)))) }
            Text([status.text, checked].compactMap(\.self).joined(separator: "\n\n"))
        }
    }
}
