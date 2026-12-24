import SwiftUI
import VendettaCore

/// A submenu with the statuses.
struct StatusPicker: View {
    let entry: LibraryEntry
    let library: LibraryModel
    let options: TrackingOptions

    var body: some View {
        Picker(selection: Binding(get: { entry.tracking.status }, set: { new in
            var tracking = entry.tracking
            tracking.status = new
            library.set(tracking, for: entry.item)
        })) {
            ForEach(options.statuses, id: \.self) { Label(Texts.said($0.label()), systemImage: $0.symbol).tag($0) }
        } label: { Label(T.library.status, systemImage: entry.tracking.status.symbol) }
            .pickerStyle(.menu)
    }
}

/// A value with what it is below, one of several side by side.
struct ValueCell<Value: View>: View {
    let title: String
    var opens = false
    var height: CGFloat = 48
    @ViewBuilder let value: Value
    @Environment(\.palette) private var palette

    var body: some View {
        VStack(spacing: 3) {
            value.font(.subheadline.weight(.semibold)).lineLimit(1).minimumScaleFactor(0.7)
            HStack(spacing: 3) {
                Text(title).lineLimit(1).minimumScaleFactor(0.8)
                if opens { Image(systemName: "chevron.right").imageScale(.small).fontWeight(.semibold) }
            }
            .font(.caption2).foregroundStyle(palette.muted)
        }
        .frame(maxWidth: .infinity, minHeight: height)
        .padding(.horizontal, 4)
        .contentShape(.rect)
        .accessibilityElement(children: .combine)
    }
}

struct TrackingEditor: View {
    let item: SeriesItem
    let options: TrackingOptions
    let original: Tracking
    let save: (Tracking?) -> Void

    @State private var status: TrackingStatus
    @State private var chapter: String
    @State private var volume: String
    @State private var value: Double?
    @State private var removing = false
    @Environment(\.dismiss) private var dismiss

    init(item: SeriesItem, options: TrackingOptions, original: Tracking, save: @escaping (Tracking?) -> Void) {
        self.item = item
        self.options = options
        self.original = original
        self.save = save
        _status = State(initialValue: original.status)
        _chapter = State(initialValue: original.chapter ?? "")
        _volume = State(initialValue: original.volume ?? "")
        _value = State(initialValue: original.score)
    }

    var body: some View {
        NavigationStack {
            ThemedForm {
                SwiftUI.Section {
                    Picker(T.library.status, selection: $status) { ForEach(options.statuses, id: \.self) { Text(Texts.said($0.label())) } }
                    field(T.library.lastChapterRead, text: $chapter, hint: item.chapter)
                    if options.volumes { field(T.library.volume, text: $volume, hint: nil) }
                    if let scale = options.score {
                        Picker(T.library.score, selection: $value) {
                            Text(T.library.noScore).tag(Double?.none)
                            ForEach(scale.options(including: original.score), id: \.self) { Text(score($0)).tag(Double?.some($0)) }
                        }
                    }
                }
                SwiftUI.Section {
                    Button(T.library.removeFromLibrary, role: .destructive) { removing = true }
                        .confirmationDialog(T.library.removeQuestion(title: item.title), isPresented: $removing, titleVisibility: .visible) {
                            Button(T.common.remove, role: .destructive) { finish(nil) }
                        } message: {
                            Text(T.library.thisAlsoDeletesYourProgress)
                        }
                }
            }
            .navigationTitle(item.title)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button(T.common.cancel) { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button(T.common.save) {
                        finish(Tracking(status: status, chapter: label(chapter), volume: label(chapter) == nil ? nil : label(volume), score: value))
                    }
                }
            }
        }
    }

    private func field(_ title: String, text: Binding<String>, hint: String?) -> some View {
        LabeledContent(title) {
            TextField(hint.map { T.library.ofTotal(total: $0) } ?? T.library.none, text: text)
                .keyboardType(.decimalPad)
                .multilineTextAlignment(.trailing)
                .monospacedDigit()
                .accessibilityLabel(title)
        }
    }

    /// Keyboards in many regions type a comma.
    private func label(_ text: String) -> String? {
        let text = text.trimmingCharacters(in: .whitespaces).replacing(",", with: ".")
        return text.isEmpty ? nil : text
    }

    private func finish(_ tracking: Tracking?) {
        if tracking != original { save(tracking) }
        dismiss()
    }
}
