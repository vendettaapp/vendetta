import SwiftUI
import VendettaCore

/// What a long press on a page offers.
// parity: reader.page-menu
struct PageMenu: ViewModifier {
    let model: ReaderModel
    @State private var shared: SharedPicture?
    @State private var reading: ReadPage?
    @State private var hiding: ReaderPage?
    @State private var isTooPlain = false
    private struct ReadPage: Identifiable {
        let id = UUID()
        let image: UIImage
    }

    func body(content: Content) -> some View {
        content
            .sheet(item: Binding(get: { model.menu }, set: { model.menu = $0 })) { page in
                NavigationStack {
                    ThemedList {
                        row(T.reader.shareOrSave, "square.and.arrow.up") { try await share(page) }
                        row(T.common.copy, "doc.on.doc") {
                            if let image = UIImage(data: try await model.store.original(page)) { UIPasteboard.general.image = image }
                        }
                        if PageText.isSupported {
                            row(T.reader.selectText2, "text.viewfinder") {
                                reading = ReadPage(image: try await model.store.piece(page, middle: model.middle(of: page)))
                            }
                        }
                        row(T.reader.useAsCover, "photo") { await model.useAsCover(page) }
                        row(T.reader.hideEverywhere, "eye.slash") { hiding = page }
                        row(T.reader.loadAgain, "arrow.clockwise") {
                            model.store.forget(page)
                            model.pager?.redraw(page)
                        }
                    }
                    .scrollBounceBehavior(.basedOnSize)
                    .contentMargins(.top, 0, for: .scrollContent)
                    .navigationTitle(T.reader.page(number: page.index + 1))
                    .navigationBarTitleDisplayMode(.inline)
                    .toolbar { ToolbarItem(placement: .confirmationAction) { Button(T.common.done) { model.menu = nil } } }
                }
                .solidSheet([.height(PageText.isSupported ? 390 : 340)])
            }
            .sheet(item: $shared) { ShareSheet(file: $0.file).presentationDetents([.medium, .large]) }
            .sheet(item: $reading) { PageText(image: $0.image) }
            .alert(T.reader.hideThisPageEverywhere, isPresented: Binding(get: { hiding != nil }, set: { if !$0 { hiding = nil } }), presenting: hiding) { page in
                Button(T.common.hide, role: .destructive) { Task { isTooPlain = await !model.hide(page) } }
                Button(T.common.cancel, role: .cancel) {}
            } message: { _ in
                Text(T.reader.pagesThatLookLikeIt)
            }
            .alert(T.reader.thisPageCantBeHidden, isPresented: $isTooPlain) {} message: {
                Text(T.reader.thereIsTooLittleOn)
            }
    }

    private func row(_ title: String, _ symbol: String, _ action: @escaping () async throws -> Void) -> some View {
        Button {
            model.menu = nil
            Task { do { try await action() } catch { if !error.isCancellation { error.core.tell() } } }
        } label: { Label { Text(title).foregroundStyle(Color.primary) } icon: { Image(systemName: symbol).foregroundStyle(.tint) } }
    }

    private func share(_ page: ReaderPage) async throws {
        let data = try await model.store.original(page)
        shared = try await SharedPicture.make(data, name: "\(model.item.title) \(model.chapter(page.chapter)?.chapter.name ?? "") \(page.index + 1)")
    }
}
