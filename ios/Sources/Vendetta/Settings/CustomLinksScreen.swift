import SwiftUI
import VendettaCore

/// Links that stand on the page of every series.
// parity: series.own-links
struct CustomLinksScreen: View {
    @State private var editing: Edited?
    @Environment(AppSettings.self) private var settings
    @Environment(\.palette) private var palette

    /// A link in the list, or a new one.
    private struct Edited: Identifiable {
        let id = UUID()
        var place: Int?
    }

    var body: some View {
        let links = settings.options.customLinks
        let suggested = suggestedCustomLinks(links: links)
        ThemedList {
            SwiftUI.Section {
                ForEach(Array(links.enumerated()), id: \.offset) { place, link in
                    Button { editing = Edited(place: place) } label: {
                        VStack(alignment: .leading, spacing: 3) {
                            Text(link.name).foregroundStyle(palette.text)
                            Text(link.urlTemplate).font(.caption).foregroundStyle(palette.muted).lineLimit(1).truncationMode(.middle)
                        }
                    }
                }
                .onMove { settings.options.customLinks.move(fromOffsets: $0, toOffset: $1) }
                .onDelete { settings.options.customLinks.remove(atOffsets: $0) }
                Button(T.ownLinks.add, systemImage: "plus") { editing = Edited() }
            } footer: { Text(T.settings.ownLinksText).muted() }
            if !suggested.isEmpty {
                SwiftUI.Section(T.ownLinks.suggestions) {
                    ForEach(suggested, id: \.name) { link in Button(link.name, systemImage: "plus") { withAnimation { settings.options.customLinks.append(link) } } }
                }
            }
        }
        .navigationTitle(T.settings.ownLinks)
        .navigationBarTitleDisplayMode(.inline)
        .toolbar { if !links.isEmpty { EditButton() } }
        .sheet(item: $editing) { edited in
            LinkEditor(link: edited.place.map { links[$0] }) { new in
                settings.options.customLinks = replaceCustomLink(links: links, old: edited.place.map { links[$0] }, new: new)
            }
            .environment(\.palette, palette)
        }
    }
}

private struct LinkEditor: View {
    let link: CustomLink?
    let save: (CustomLink) -> Void
    @State private var name = ""
    @State private var address = ""
    @Environment(\.dismiss) private var dismiss
    @Environment(\.palette) private var palette

    var body: some View {
        let usable = parseCustomLink(name: name, address: address)
        NavigationStack {
            ThemedForm {
                SwiftUI.Section {
                    TextField(T.categories.name, text: $name)
                    TextField(T.ownLinks.address, text: $address).keyboardType(.URL).textInputAutocapitalization(.never).autocorrectionDisabled()
                } footer: { Text(T.ownLinks.how(placeholder: "{title}")).muted() } // not translated
            }
            .navigationTitle(link?.name ?? T.ownLinks.add)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button(T.common.cancel) { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button(T.common.save) {
                        if let usable { save(usable) }
                        dismiss()
                    }
                    .disabled(usable == nil)
                }
            }
        }
        .tint(palette.link)
        .opaqueSheet()
        .onAppear { if let link { (name, address) = (link.name, link.urlTemplate) } }
    }
}
