import SwiftUI
import VendettaCore

enum ReaderSheet: String, Identifiable {
    case settings, chapters, pages
    var id: String { rawValue }
}

/// All round buttons of the reader.
struct RoundLabel: View {
    let symbol: String
    @Environment(\.isEnabled) private var isEnabled

    var body: some View {
        Image(systemName: symbol).font(.body.weight(.semibold)).opacity(isEnabled ? 1 : 0.4)
            .frame(width: 44, height: 44).pillOverPage()
    }
}

/// One of the core's buttons, either at the bottom of the reader or as a row of its menu.
struct ReaderAction: View {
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
            choice(model.mode.symbol, Binding(get: { model.mode }, set: { ReaderSettings.shared.setMode($0 == model.usual ? .automatic : $0, for: series) })) {
                ForEach(ReaderMode.allCases.filter { $0 != .automatic }, id: \.self) { Label(Texts.said($0.label()), systemImage: $0.symbol).tag($0) }
            }
        case .rotation:
            choice(button.symbol(), Binding(get: { model.options.rotation }, set: { new in ReaderSettings.shared.change { try $0.setReaderRotation(series: series, rotation: new) } })) {
                ForEach(ReaderRotation.allCases, id: \.self) { Text(Texts.said($0.label())).tag($0) }
            }
        case .source:
            choice(button.symbol(), Binding(get: { model.current.link }, set: { $0.map(model.use) })) {
                ForEach(model.links, id: \.self) { Text($0.sourceName).tag(SourceLink?.some($0)) }
            }
        case .crop: toggle(isCropped, "crop") { new in ReaderSettings.shared.change { try $0.setReaderCrop(series: series, mode: model.mode, on: new) } }
        case .bookmark: toggle(model.bookmarks.contains(model.current.id), "bookmark") { _ in model.bookmark(model.current.chapter) }
        case .comments:
            if isInMenu {
                CommentMenu(title: Texts.said(button.label()), open: comment).environment(model.app)
            } else if let site = model.app.chapterComments.first, model.app.chapterComments.count == 1 {
                action { comment(site) }.overlay(alignment: .bottomTrailing) { ProviderIcon(provider: site, size: 18).offset(x: 1, y: 1).allowsHitTesting(false) }
            } else {
                Menu { CommentChoices(open: comment).environment(model.app) } label: { label(Texts.said(button.label()), button.symbol()) }
            }
        // A `ShareLink` does nothing in the reader's menu.
        case .share: action { model.address.map(Browser.share) }
        }
    }

    private var series: String { model.item.id }
    private func comment(_ site: CommentsProvider) { model.commented = OpenedComments(site, model.current.chapter, of: series) }
    private var isCropped: Bool { model.mode.isStrip() ? model.options.cropsStrips : model.options.cropsPages }

    @ViewBuilder private func label(_ name: String, _ symbol: String) -> some View {
        if isInMenu { Label(name, systemImage: symbol) } else { RoundLabel(symbol: symbol).accessibilityElement().accessibilityLabel(name) }
    }
    private func action(_ name: String? = nil, _ symbol: String? = nil, _ work: @escaping () -> Void) -> some View {
        Button(action: work) { label(name ?? Texts.said(button.label()), symbol ?? button.symbol()) }.buttonStyle(.plain)
    }
    /// Filled while it is on.
    @ViewBuilder private func toggle(_ isOn: Bool, _ symbol: String, _ change: @escaping (Bool) -> Void) -> some View {
        if isInMenu {
            Toggle(Texts.said(button.label()), systemImage: symbol, isOn: Binding(get: { isOn }, set: change))
        } else {
            action(nil, symbol) { change(!isOn) }
                .symbolVariant(isOn && symbol == "bookmark" ? .fill : .none)
                .foregroundStyle(isOn ? AnyShapeStyle(.yellow) : AnyShapeStyle(.white))
                .accessibilityAddTraits(isOn ? .isSelected : [])
        }
    }
    @ViewBuilder private func choice<Value: Hashable>(_ symbol: String, _ value: Binding<Value>, @ViewBuilder _ options: () -> some View) -> some View {
        if isInMenu {
            Picker(Texts.said(button.label()), systemImage: symbol, selection: value, content: options).pickerStyle(.menu)
        } else {
            Menu { Picker(Texts.said(button.label()), selection: value, content: options) } label: { label(Texts.said(button.label()), symbol) }
        }
    }
}
