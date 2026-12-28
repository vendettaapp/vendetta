import SwiftUI
import VendettaCore

/// The menu that a long press on a page opens.
// parity: reader.page-menu
struct PageMenu: ViewModifier {
    let model: ReaderModel
    @State private var sharedPicture: SharedImage?
    @State private var recognizedPage: RecognizedPage?
    private struct RecognizedPage: Identifiable {
        let id = UUID()
        let image: UIImage
    }

    func body(content: Content) -> some View {
        content
            .sheet(item: Binding(get: { model.menuPage }, set: { model.menuPage = $0 })) { page in
                NavigationStack {
                    ThemedList {
                        row(T.reader.shareOrSave, "square.and.arrow.up") { try await share(page) }
                        row(T.common.copy, "doc.on.doc") {
                            if let image = UIImage(data: try await model.loader.originalData(page)) {
                                UIPasteboard.general.image = image
                                model.showNotice(.copied)
                            }
                        }
                        row(T.reader.cutOut, "crop") { try await model.startCrop(page) }
                        if PageText.isSupported {
                            row(T.reader.selectText2, "text.viewfinder") {
                                recognizedPage = RecognizedPage(image: try await model.loader.visibleCrop(page, centerY: model.visibleCenter(of: page)))
                            }
                        }
                        // parity: reader.favorite-pages
                        if model.favorite(page) == nil { row(T.reader.addToFavoritePages, "heart") { await model.toggleFavorite(page) } } else {
                            row(T.reader.removeFromFavoritePages, "heart.slash") { await model.toggleFavorite(page) }
                        }
                        row(T.reader.useAsCover, "photo") { await model.useAsCover(page) }
                        row(T.reader.hideEverywhere, "eye.slash") {
                            await model.selectArea(page, area: defaultEraseArea(heightRatio: page.heightRatio.map(Double.init), centerY: model.visibleCenter(of: page)))
                        }
                        row(T.reader.hideOnlyHere, "rectangle.slash") { model.skipPages([page]) }
                        if !page.erasedHashes.isEmpty { row(T.reader.showWhatWasHidden, "eye") { model.unhide(page.erasedHashes) } }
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
                .opaqueSheet([.height((PageText.isSupported ? 540 : 490) + (page.erasedHashes.isEmpty ? 0 : 50))])
            }
            .sheet(item: $sharedPicture) { ShareSheet(files: [$0.file]).presentationDetents([.medium, .large]) }
            .sheet(item: $recognizedPage) { PageText(image: $0.image) }
    }

    private func row(_ title: String, _ symbol: String, _ action: @escaping () async throws -> Void) -> some View {
        Button {
            model.menuPage = nil
            Task { do { try await action() } catch { if !error.isCancellation { error.core.tell() } } }
        } label: { Label { Text(title).foregroundStyle(Color.primary) } icon: { Image(systemName: symbol).foregroundStyle(.tint) } }
    }

    private func share(_ page: ReaderPage) async throws {
        let data = try await model.loader.originalData(page)
        sharedPicture = try await SharedImage.writeFile(data, name: model.fileName(of: page))
    }
}
