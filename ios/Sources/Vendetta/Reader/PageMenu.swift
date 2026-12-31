import SwiftUI
import VendettaCore

/// The menu that a long press on a page opens.
// parity: reader.page-menu
struct PageMenu: ViewModifier {
    let model: ReaderModel
    @State private var sharedPicture: SharedImage?
    @State private var recognizedPage: RecognizedPage?
    @Environment(\.palette) private var palette
    private struct RecognizedPage: Identifiable {
        let id = UUID()
        let image: UIImage
    }

    func body(content: Content) -> some View {
        content
            .sheet(item: Binding(get: { model.menuPage }, set: { model.menuPage = $0 })) { page in
                NavigationStack {
                    ThemedList {
                        // What is needed most comes first.
                        row(T.reader.shareOrSave, "square.and.arrow.up") { try await share(page) }
                        // parity: reader.favorite-pages
                        if model.favorite(page) == nil { row(T.reader.addToFavoritePages, "heart") { await model.toggleFavorite(page) } } else {
                            row(T.reader.removeFromFavoritePages, "heart.slash") { await model.toggleFavorite(page) }
                        }
                        row(T.reader.cutOut, "crop") { try await model.startCrop(page) }
                        if PageText.isSupported {
                            row(T.reader.selectText2, "text.viewfinder") {
                                recognizedPage = RecognizedPage(image: try await model.loader.visibleCrop(page, centerY: model.visibleCenter(of: page)))
                            }
                        }
                        row(T.reader.useAsCover, "photo") { await model.useAsCover(page) }
                        // parity: reader.wide-page
                        if !model.otherOptions(for: page).isEmpty {
                            menu(T.reader.widePage, "rectangle.split.2x1") {
                                ForEach(model.otherOptions(for: page), id: \.region) { option in
                                    button(option.label, option.region == .whole ? "rectangle" : option.region == .left ? "rectangle.lefthalf.filled" : "rectangle.righthalf.filled") { model.show(page, as: option) }
                                }
                            }
                        }
                        // parity: reader.pages-by-hand
                        if !model.mode.isLongStrip() {
                            menu(T.reader.joinOrSplit, "square.split.1x2") {
                                if model.canJoin(page) { button(T.reader.joinWithNext, "arrow.down.to.line") { try await model.joinWithNext(page) } }
                                button(T.reader.splitThisPage, "scissors") { try await model.startSplit(page) }
                                if model.hasRebuiltPages(page) { button(T.reader.showOriginalImages, "arrow.uturn.backward") { try await model.showOriginalImages(page) } }
                                if model.canRebuildAgain(page) { button(T.settings.separatePages, "wand.and.stars") { model.rebuildAgain(page) } }
                            }
                        }
                        menu(T.common.hide, "eye.slash") {
                            button(T.reader.hideOnlyHere, "rectangle.slash") { model.skipPages([page]) }
                            button(T.reader.hideEverywhere, "eye.slash") {
                                await model.selectArea(page, area: defaultEraseArea(heightRatio: page.heightRatio.map(Double.init), centerY: model.visibleCenter(of: page)))
                            }
                            if !page.erasedHashes.isEmpty { button(T.reader.showWhatWasHidden, "eye") { model.unhide(page.erasedHashes) } }
                        }
                        row(T.reader.loadAgain, "arrow.clockwise") {
                            model.loader.reload(page)
                            model.viewer?.redraw(page)
                        }
                    }
                    .scrollBounceBehavior(.basedOnSize)
                    .contentMargins(.top, 0, for: .scrollContent)
                    .navigationTitle(T.reader.page(number: page.index + 1))
                    .navigationBarTitleDisplayMode(.inline)
                    .toolbar { ToolbarItem(placement: .confirmationAction) { Button(T.common.done) { model.menuPage = nil } } }
                }
                .opaqueSheet([.height(90 + 50 * CGFloat(rowCount(page)))])
            }
            .sheet(item: $sharedPicture) { ShareSheet(files: [$0.file]).presentationDetents([.medium, .large]) }
            .sheet(item: $recognizedPage) { PageText(image: $0.image) }
    }

    private func rowCount(_ page: ReaderPage) -> Int { 6 + (PageText.isSupported ? 1 : 0) + (model.otherOptions(for: page).isEmpty ? 0 : 1) + (model.mode.isLongStrip() ? 0 : 1) }

    private func row(_ title: String, _ symbol: String, _ action: @escaping () async throws -> Void) -> some View {
        Button { perform(action) } label: { label(title, symbol) }
    }
    private func menu(_ title: String, _ symbol: String, @ViewBuilder _ content: () -> some View) -> some View {
        Menu(content: content) {
            HStack {
                label(title, symbol)
                Spacer()
                Image(systemName: "chevron.up.chevron.down").font(.caption2.weight(.semibold)).foregroundStyle(palette.muted)
            }
            .contentShape(.rect)
        }
    }
    /// In a menu, where the system colors it.
    private func button(_ title: String, _ symbol: String, _ action: @escaping () async throws -> Void) -> some View {
        Button(title, systemImage: symbol) { perform(action) }
    }
    private func label(_ title: String, _ symbol: String) -> some View {
        Label { Text(title).foregroundStyle(Color.primary) } icon: { Image(systemName: symbol).foregroundStyle(.tint) }
    }
    private func perform(_ action: @escaping () async throws -> Void) {
        model.menuPage = nil
        Task { do { try await action() } catch { if !error.isCancellation { error.core.tell() } } }
    }

    private func share(_ page: ReaderPage) async throws {
        let data = try await model.loader.originalData(page)
        sharedPicture = try await SharedImage.writeFile(data, name: model.fileName(of: page))
    }
}
