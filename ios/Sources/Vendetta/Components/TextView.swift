import SwiftUI
import VendettaCore

struct TextView: View {
    let set: TextSet

    var body: some View {
        switch set.layout {
        case .plain:
            VStack(alignment: .leading, spacing: 6) {
                if let title = set.title { Text(title).font(.subheadline.weight(.semibold)).padding(.horizontal, Sizes.margin) }
                ExpandableText(text: set.text)
                if let button = set.button { ActionRow(buttons: [button]).padding(.top, 6) }
            }
        case .box: NoticeView(title: set.title, text: set.text, icon: set.icon, tone: set.tone, button: set.button)
        case .page:
            ContentUnavailableView {
                Label(set.title ?? "", systemImage: symbol(set.icon) ?? "tray")
            } description: {
                if !set.text.isEmpty { Text(set.text) }
            } actions: {
                if let button = set.button { ActionRow(buttons: [button]) }
            }
        }
    }
}

private struct NoticeView: View {
    let title: String?
    let text: String
    let icon: String?
    let tone: NoticeTone
    let button: ActionButton?
    @Environment(\.palette) private var palette

    var body: some View {
        let tint: Color? = switch tone {
        case .plain: nil
        case .info: palette.link
        case .good: palette.named("positive") ?? .green
        case .warning: .orange
        }
        HStack(alignment: .top, spacing: 12) {
            if let icon = symbol(icon) { Image(systemName: icon).font(.headline).foregroundStyle(tint ?? palette.link).frame(width: 24) }
            VStack(alignment: .leading, spacing: 4) {
                if let title { Text(title).font(.subheadline.weight(.semibold)).foregroundStyle(palette.text) }
                Text(text).font(.footnote).foregroundStyle(title == nil ? palette.text : palette.muted)
                if let button {
                    Opens(action: button.action) { Text(button.title).font(.footnote.weight(.semibold)).foregroundStyle(palette.link).frame(minHeight: 32).contentShape(.rect) }
                }
            }
            Spacer(minLength: 0)
        }
        .padding(palette.inset(14, isTinted: tint != nil))
        .panel(palette, tint: tint)
        .padding(.horizontal, Sizes.margin)
    }
}
