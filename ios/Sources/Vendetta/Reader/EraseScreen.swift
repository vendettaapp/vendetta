import SwiftUI
import VendettaCore

/// Lets the user select the area of a page to hide in all chapters.
// parity: reader.hide-page
struct EraseScreen: View {
    let model: ReaderModel
    let eraseDraft: EraseDraft
    /// In pixels of the page.
    @State private var box: CGRect
    @State private var isTooPlain = false
    @State private var isBusy = false
    @Environment(\.palette) private var palette

    init(model: ReaderModel, eraseDraft: EraseDraft) {
        (self.model, self.eraseDraft) = (model, eraseDraft)
        let start = eraseDraft.area
        _box = State(initialValue: CGRect(x: Int(start.x), y: Int(start.y), width: Int(start.width), height: Int(start.height)))
    }
    private var fullPage: CGRect { CGRect(x: 0, y: 0, width: Int(eraseDraft.copy.originalWidth), height: Int(eraseDraft.copy.originalHeight)) }

    var body: some View {
        CropBoxScreen(pages: [(eraseDraft.page, fullPage)], canvas: fullPage.size, hint: T.reader.fitTheBox, box: $box, cancel: cancel) {
            Button { box = fullPage } label: { CropBoxLabel(text: T.reader.wholePage).pill(prominent: false, palette: palette, isOverPage: true) }
            Button {
                isBusy = true
                Task {
                    isTooPlain = await !model.hideArea(selectedArea, of: eraseDraft)
                    isBusy = false
                }
            } label: { CropBoxLabel(text: T.reader.hideItEverywhere).foregroundStyle(palette.onPrimary).pill(prominent: true, palette: palette) }
                .disabled(isBusy)
        }
        .alert(T.reader.thisPageCantBeHidden, isPresented: $isTooPlain) {} message: { Text(T.reader.thereIsTooLittleOn) }
    }
    /// Not possible while the area is being hidden.
    private func cancel() { if !isBusy { model.eraseDraft = nil } }
    private var selectedArea: PixelRect {
        let box = box.integral.intersection(fullPage)
        return PixelRect(x: UInt32(box.minX), y: UInt32(box.minY), width: UInt32(box.width), height: UInt32(box.height))
    }
}
