import SwiftUI
import VendettaCore

/// Characters, authors and people whom the user follows.
// parity: page.people, series.friends
struct PeopleView: View {
    let items: [Person]
    let layout: Flow
    @Environment(\.palette) private var palette
    @Environment(\.perform) private var perform

    var body: some View {
        if layout == .rail {
            Sideways { LazyHStack(alignment: .top, spacing: Sizes.gap) { people.frame(width: 96) }.scrollTargetLayout() }.scrollTargetBehavior(.viewAligned)
        } else {
            LazyVGrid(columns: [GridItem(.adaptive(minimum: 96), spacing: Sizes.gap, alignment: .top)], spacing: 16) { people }.padding(.horizontal, Sizes.margin)
        }
    }

    private var people: some View {
        ForEach(items.withStableKeys { [$0.name, $0.detail, $0.image] }) { row in
            let person = row.value
            if let action = person.action {
                Button { perform(action) } label: { card(person) }.buttonStyle(PressStyle()).accessibilityElement(children: .combine)
            } else {
                card(person).accessibilityElement(children: .combine)
            }
        }
    }

    private func card(_ person: Person) -> some View {
        let isRound = palette.style.hasRoundFaces
        let shape = isRound ? AnyShape(.circle) : AnyShape(.rect(cornerRadius: palette.cornerRadius, style: .continuous))
        return VStack(alignment: isRound ? .center : .leading, spacing: 6) {
            // Faces are at the top of portraits.
            Color.clear.aspectRatio(isRound ? 1 : 96 / 108, contentMode: .fit)
                // In a row, a longer name must not take from the picture.
                .frame(height: layout == .rail ? (isRound ? 96 : 108) : nil)
                .overlay(alignment: .top) { RemoteImage(person.image, size: 160, icon: "person.fill").aspectRatio(isRound ? 1 : person.image == nil ? 96 / 108 : 0.7, contentMode: .fill) }
                .clipShape(shape)
            VStack(alignment: isRound ? .center : .leading, spacing: 1) {
                Text(person.name).font(.footnote.weight(.semibold)).foregroundStyle(palette.text).lineLimit(2)
                if let detail = person.detail { Text(detail).font(.caption).foregroundStyle(palette.muted).lineLimit(1) }
                if let note = person.note { Text(note).font(.caption).foregroundStyle(palette.muted).lineLimit(1) }
            }
            .multilineTextAlignment(isRound ? .center : .leading)
        }
        .contentShape(.rect)
    }
}
