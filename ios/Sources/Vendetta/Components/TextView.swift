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
                if let button = set.button { ActionRow(buttons: [button], alignment: .leading).padding(.top, 6) }
            }
        case .box: NoticeView(title: set.title, text: set.text, icon: set.icon, tone: set.tone, button: set.button)
        case .intro: IntroView(set: set)
        case .page:
            ContentUnavailableView {
                Label(set.title ?? "", systemImage: symbol(set.icon) ?? "tray")
            } description: {
                if !set.text.isEmpty { Text(set.text) }
            } actions: {
                if let button = set.button { ActionRow(buttons: [button]) }
            }
            .readableInCenter()
        }
    }
}

/// What a page is about.
private struct IntroView: View {
    let set: TextSet
    @Environment(\.palette) private var palette

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack(alignment: .top, spacing: 14) {
                if set.image != nil {
                    RemoteImage(set.image, size: 200, isMature: set.mature).frame(width: 96, height: 96).clipShape(.rect(cornerRadius: palette.cornerRadius, style: .continuous))
                }
                VStack(alignment: .leading, spacing: 5) {
                    if let title = set.title { Text(title).font(.title3.bold()).foregroundStyle(palette.text).lineLimit(3).fixedSize(horizontal: false, vertical: true).accessibilityAddTraits(.isHeader) }
                    ForEach(Array(set.by.enumerated()), id: \.offset) { _, person in
                        ActionLink(action: person.action) {
                            Label(person.text, systemImage: "person.fill").labelStyle(TightLabel()).font(.subheadline.weight(.semibold))
                                .foregroundStyle(person.action == nil ? palette.muted : palette.link).lineLimit(1).contentShape(.rect)
                        }
                    }
                    let facts = [set.note, set.updatedAt.flatMap(Dates.age)].compactMap(\.self)
                    if !facts.isEmpty { Text(facts.joined(separator: " · ")).font(.footnote).foregroundStyle(palette.muted) }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .padding(.horizontal, Sizes.margin)
            if !set.text.isEmpty { ExpandableText(text: set.text) }
            if !set.buttons.isEmpty { ActionRow(buttons: set.buttons, alignment: .leading) }
        }
        .padding(.vertical, Sizes.margin)
        .panel(palette)
        .padding(.horizontal, Sizes.margin)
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
        case .good: palette.colorNamed("positive") ?? .green
        case .warning: .orange
        }
        HStack(alignment: .top, spacing: 12) {
            if let icon = symbol(icon) { Image(systemName: icon).font(.headline).foregroundStyle(tint ?? palette.link).frame(width: 24) }
            VStack(alignment: .leading, spacing: 4) {
                if let title { Text(title).font(.subheadline.weight(.semibold)).foregroundStyle(palette.text) }
                Text(text).font(.footnote).foregroundStyle(title == nil ? palette.text : palette.muted).readable()
                if let button {
                    ActionLink(action: button.action) { Text(button.title).font(.footnote.weight(.semibold)).foregroundStyle(palette.link).frame(minHeight: 32).contentShape(.rect) }
                }
            }
            Spacer(minLength: 0)
        }
        .padding(palette.inset(14, isTinted: tint != nil))
        .panel(palette, tint: tint)
        .padding(.horizontal, Sizes.margin)
    }
}
