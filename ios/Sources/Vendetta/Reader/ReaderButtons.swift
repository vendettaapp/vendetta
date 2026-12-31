import SwiftUI
import VendettaCore

enum ReaderSheet: String, Identifiable {
    case settings, chapters, pages
    var id: String { rawValue }
}

/// The label of the reader's round buttons.
struct RoundLabel: View {
    let symbol: String
    @Environment(\.isEnabled) private var isEnabled

    var body: some View {
        Image(systemName: symbol).font(.body.weight(.semibold)).opacity(isEnabled ? 1 : 0.4)
            .frame(width: 44, height: 44).pillOverPage()
    }
}

/// A button of the reader, either at the bottom or as an item of the menu.
struct ReaderButtonView: View {
    let button: ReaderButton
    let model: ReaderModel
    @Binding var sheet: ReaderSheet?
    let isInMenu: Bool

    var body: some View {
        switch button {
        case .chapters: action { sheet = .chapters }
        case .pages: action { sheet = .pages }
        case .settings: action { sheet = .settings }
        case .automatic:
            action(model.isAutomatic ? T.readerButton.stopAutomaticReading : nil, model.isAutomatic ? "pause.fill" : nil) {
                model.isAutomatic.toggle()
                if model.isAutomatic { model.showsControls = false }
            }
        case .mode:
            choice(model.mode.symbol, Binding(get: { model.mode }, set: { ReaderSettings.shared.setMode($0 == model.defaultMode ? .automatic : $0, for: model.scope) })) {
                ForEach(ReaderMode.allCases.filter { $0 != .automatic }, id: \.self) { Label(Texts.observed($0.label()), systemImage: $0.symbol).tag($0) }
            }
        case .rotation:
            choice(button.symbol(), Binding(get: { model.options.rotation }, set: { new in ReaderSettings.shared.change { try $0.setReaderRotation(scope: model.scope, rotation: new) } })) {
                ForEach(ReaderRotation.allCases, id: \.self) { Text(Texts.observed($0.label())).tag($0) }
            }
        case .source:
            if isInMenu { sources.pickerStyle(.menu) } else { Menu { sources } label: { label(Texts.observed(button.label()), button.symbol()) } }
        case .crop: toggle(isCropped, "crop") { new in ReaderSettings.shared.change { try $0.setReaderCrop(scope: model.scope, mode: model.mode, on: new) } }
        case .bookmark: toggle(model.bookmarks.contains(model.current.id), "bookmark") { _ in model.toggleBookmark(model.current.chapter) }
        case .favoritePage:
            let page = model.current.pages.indices.contains(model.page) ? model.current.pages[model.page] : nil
            toggle(page.flatMap(model.favorite) != nil, "heart") { _ in if let page { Task { await model.toggleFavorite(page) } } }
        case .comments:
            if isInMenu {
                CommentMenu(title: Texts.observed(button.label()), open: comment).environment(model.app)
            } else if let site = model.app.chapterComments.first, model.app.chapterComments.count == 1 {
                action { comment(site) }.overlay(alignment: .bottomTrailing) { ProviderIcon(provider: site, size: 18).offset(x: 1, y: 1).allowsHitTesting(false) }
            } else {
                Menu { CommentChoices(open: comment).environment(model.app) } label: { label(Texts.observed(button.label()), button.symbol()) }
            }
        // A `ShareLink` does nothing in this menu.
        case .share: action { model.chapterUrl.map(Browser.share) }
        // parity: reader.shift-pairs
        case .shiftPagePairs: toggle(model.isShifted, button.symbol()) { _ in model.shiftPairs() }
        }
    }

    /// Lets the user pick another source or another version of the chapter.
    @ViewBuilder private var sources: some View {
        if model.links.count > 1 {
            Picker(Texts.observed(button.label()), systemImage: button.symbol(), selection: Binding(get: { model.current.link }, set: { $0.map { model.switchSource(to: $0) } })) {
                ForEach(model.links, id: \.self) { Text($0.sourceName).tag(SourceLink?.some($0)) }
            }
            Button(T.reader.compareSources, systemImage: "rectangle.on.rectangle") { model.compareSources() }.disabled(!model.canCompareSources)
        }
        // parity: reader.releases
        if !model.current.releases.isEmpty {
            SwiftUI.Section(isInMenu ? "" : T.reader.releases) {
                Picker(T.reader.releases, systemImage: "person.2", selection: Binding(get: { model.current.sourceChapter }, set: { $0.map(model.openRelease) })) {
                    ForEach(model.current.releases, id: \.id) { Text($0.releaseLabel()).tag(SourceChapter?.some($0)) }
                }
            }
        }
    }

    private func comment(_ site: CommentsProvider) { model.openComments = CommentsPresentation(site, model.current.chapter, of: model.item.id) }
    private var isCropped: Bool { model.mode.isLongStrip() ? model.options.cropsLongStrips : model.options.cropsPages }

    @ViewBuilder private func label(_ name: String, _ symbol: String) -> some View {
        if isInMenu { Label(name, systemImage: symbol) } else { RoundLabel(symbol: symbol).accessibilityElement().accessibilityLabel(name) }
    }
    private func action(_ name: String? = nil, _ symbol: String? = nil, _ onTap: @escaping () -> Void) -> some View {
        Button(action: onTap) { label(name ?? Texts.observed(button.label()), symbol ?? button.symbol()) }.buttonStyle(.plain)
    }
    /// Shows a filled symbol while it is on.
    @ViewBuilder private func toggle(_ isOn: Bool, _ symbol: String, _ change: @escaping (Bool) -> Void) -> some View {
        if isInMenu {
            Toggle(Texts.observed(button.label()), systemImage: symbol, isOn: Binding(get: { isOn }, set: change))
        } else {
            action(nil, symbol) { change(!isOn) }
                .symbolVariant(isOn && ["bookmark", "heart"].contains(symbol) ? .fill : .none)
                .foregroundStyle(isOn ? AnyShapeStyle(.yellow) : AnyShapeStyle(.white))
                .accessibilityAddTraits(isOn ? .isSelected : [])
        }
    }
    @ViewBuilder private func choice<Value: Hashable>(_ symbol: String, _ value: Binding<Value>, @ViewBuilder _ options: () -> some View) -> some View {
        if isInMenu {
            Picker(Texts.observed(button.label()), systemImage: symbol, selection: value, content: options).pickerStyle(.menu)
        } else {
            Menu { Picker(Texts.observed(button.label()), selection: value, content: options) } label: { label(Texts.observed(button.label()), symbol) }
        }
    }
}
