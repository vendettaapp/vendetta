import SwiftUI
import VendettaCore

/// A submenu with the statuses.
struct StatusPicker: View {
    let entry: LibraryEntry
    let library: LibraryModel
    let options: TrackingOptions

    var body: some View {
        Picker(selection: Binding(get: { entry.tracking.status }, set: { new in
            library.set(entry.tracking.withStatus(status: new, item: entry.item), for: entry.item)
        })) {
            ForEach(options.statuses, id: \.self) { Label(Texts.observed($0.label()), systemImage: $0.symbol).tag($0) }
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

/// Everything that the tracker keeps about a series: what changes often first, the rest below.
// parity: series.tracking-details
struct TrackingEditor: View {
    let tracker: String
    let item: SeriesItem
    let options: TrackingOptions
    let original: Tracking
    let save: (Tracking?) -> Void

    @State private var edited: Tracking
    @State private var chapter: String
    @State private var volume: String
    @State private var rereads: String
    @State private var note: String
    @State private var firstChapter = ""
    @State private var chapterOffsetText = ""
    /// What its own tracker has a place for. A list across trackers has series of many.
    @State private var sheet: TrackingDetails?
    @State private var removing = false
    @Environment(\.dismiss) private var dismiss
    @Environment(AppModel.self) private var app

    init(tracker: String, item: SeriesItem, options: TrackingOptions, original: Tracking, save: @escaping (Tracking?) -> Void) {
        self.tracker = tracker
        self.item = item
        self.options = options
        self.original = original
        self.save = save
        _edited = State(initialValue: original)
        _chapter = State(initialValue: original.chapter ?? "")
        _volume = State(initialValue: original.volume ?? "")
        _rereads = State(initialValue: original.rereads.map(String.init) ?? "")
        _note = State(initialValue: original.note ?? "")
    }

    var body: some View {
        NavigationStack {
            ThemedForm {
                SwiftUI.Section {
                    Picker(T.library.status, selection: Binding(get: { edited.status }, set: choose)) { ForEach(options.statuses, id: \.self) { Text(Texts.observed($0.label())) } }
                    field(T.library.lastChapterRead, text: $chapter, hint: item.chapter)
                    chapterStepper
                    if options.volumes { field(T.library.volume, text: $volume, hint: nil) }
                    if let scale = options.score {
                        Picker(T.library.score, selection: $edited.score) {
                            Text(T.library.noScore).tag(Double?.none)
                            ForEach(scale.options(including: original.score), id: \.self) { Text(score($0)).tag(Double?.some($0)) }
                        }
                    }
                }
                if let sheet {
                    details(sheet)
                    chapterOffsetSection(sheet)
                }
                SwiftUI.Section {
                    Button(T.library.removeFromLibrary, role: .destructive) { removing = true }
                        .confirmationDialog(T.library.removeQuestion(title: item.title), isPresented: $removing, titleVisibility: .visible) {
                            RemoveButtons(tracker: tracker, series: [item.id]) { finish(nil) }
                        } message: {
                            Text(T.library.thisAlsoDeletesYourProgress)
                        }
                }
            }
            .navigationTitle(item.title)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button(T.common.cancel) { dismiss() } }
                ToolbarItem(placement: .confirmationAction) { Button(T.common.save) { finish(editedTracking) } }
            }
        }
        .interactiveDismissDisabled(note != original.note ?? "")
        .onAppear {
            guard sheet == nil, let known = app.core.logErrors({ try $0.trackingDetails(tracker: tracker, series: item.id) }) else { return }
            sheet = known
            if known.firstChapter > 0 { firstChapter = "\(known.firstChapter)" }
            if let by = known.chapterOffset, by != 0 { chapterOffsetText = "\(by)" }
        }
        .task {
            guard sheet?.options.keeps.contains(.lists) == true, let lists = try? await app.core.fetchTrackerLists(tracker: tracker, series: item.id) else { return }
            sheet?.lists = lists
        }
    }

    /// The chapter that goes along with it is there to see before it is saved.
    private func choose(_ status: TrackingStatus) {
        let new = editedTracking.withStatus(status: status, item: item)
        (edited.status, chapter, volume) = (status, new.chapter ?? "", new.volume ?? "")
    }

    @ViewBuilder private func details(_ sheet: TrackingDetails) -> some View {
        let keeps = sheet.options.keeps
        if keeps.contains(where: [.startedAt, .finishedAt, .rereads].contains) {
            SwiftUI.Section {
                if keeps.contains(.startedAt) { DateRow(title: T.library.started, date: $edited.startedAt) }
                if keeps.contains(.finishedAt) { DateRow(title: T.library.finished, date: $edited.finishedAt) }
                if keeps.contains(.rereads) { field(T.library.timesReread, text: $rereads, hint: nil, keyboard: .numberPad) }
            }
        }
        if keeps.contains(where: [.lists, .priority, .private, .note].contains) {
            SwiftUI.Section {
                if keeps.contains(.lists) {
                    NavigationLink { TrackerListsSheet(sheet: sheet, picked: $edited.lists) } label: {
                        LabeledContent(T.library.lists, value: edited.lists.isEmpty ? T.library.none : edited.lists.formatted(.list(type: .and, width: .narrow).locale(Texts.locale))).lineLimit(1)
                    }
                }
                if keeps.contains(.priority) {
                    Picker(T.library.priority, selection: $edited.priority) {
                        // Trackers that have one don't let go of it.
                        if original.priority == nil { Text(T.library.none).tag(Priority?.none) }
                        ForEach([Priority.high, .medium, .low], id: \.self) { Text(Texts.observed($0.label())).tag(Priority?.some($0)) }
                    }
                }
                if keeps.contains(.private) { Toggle(T.library.private, isOn: $edited.isPrivate) }
                if keeps.contains(.note) { TextField(T.library.noteOn(tracker: sheet.trackerName), text: $note, axis: .vertical).lineLimit(3...) }
            } footer: {
                if keeps.contains(.note), sheet.options.openNotes { Text(T.library.notesAreOpen(tracker: sheet.trackerName)) }
            }
        }
    }

    // parity: series.counting
    private func chapterOffsetSection(_ sheet: TrackingDetails) -> some View {
        SwiftUI.Section {
            field(T.library.startedAtChapter, text: $firstChapter, hint: nil, keyboard: .numberPad)
            if sheet.chapterOffset != nil { field(T.library.addToNumbers, text: $chapterOffsetText, hint: nil, keyboard: .numbersAndPunctuation) }
        } footer: {
            Text(Texts.joinSentences(T.library.earlierChaptersDontCount, sheet.chapterOffset == nil ? nil : VendettaCore.chapterOffsetText(ahead: parsedChapterOffset)))
        }
    }

    /// Nothing counts before it is saved.
    // parity: library.steps
    private var chapterStepper: some View {
        HStack(spacing: 10) {
            step("minus", T.library.oneLess, -1).disabled(label(chapter) == nil)
            step("plus", T.library.oneMore, 1)
            Spacer(minLength: 0)
            if let newest = item.chapter { Button(T.library.newest(number: newest)) { chapter = newest }.buttonStyle(.bordered).disabled(label(chapter) == newest) }
        }
        .font(.subheadline.weight(.medium)).monospacedDigit()
        // Otherwise the line below begins under the last button.
        .alignmentGuide(.listRowSeparatorLeading) { _ in 0 }
    }
    private func step(_ symbol: String, _ name: String, _ by: Int32) -> some View {
        Button { chapter = stepChapter(chapter: chapter, by: by) } label: { Image(systemName: symbol).frame(width: 34, height: 24) }
            .buttonStyle(.bordered).buttonRepeatBehavior(.enabled).accessibilityLabel(name)
    }

    private func field(_ title: String, text: Binding<String>, hint: String?, keyboard: UIKeyboardType = .decimalPad) -> some View {
        // `LabeledContent` would give the number half of the row, and cut the title.
        HStack(spacing: Sizes.gap) {
            Text(title).layoutPriority(1).accessibilityHidden(true)
            TextField(hint.map { T.library.ofTotal(total: $0) } ?? T.library.none, text: text)
                .keyboardType(keyboard)
                .frame(minWidth: 64)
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

    private var parsedChapterOffset: Int32 { Int32(chapterOffsetText.trimmingCharacters(in: .whitespaces)) ?? 0 }
    private var editedTracking: Tracking {
        var result = edited
        result.chapter = label(chapter)
        result.volume = result.chapter == nil ? nil : label(volume)
        result.rereads = UInt32(rereads.trimmingCharacters(in: .whitespaces)).flatMap { $0 > 0 ? $0 : nil }
        // One that wasn't touched stays as it is, with the empty lines that it may have.
        if note != original.note ?? "" { result.note = Optional(note.trimmingCharacters(in: .whitespacesAndNewlines)).flatMap { $0.isEmpty ? nil : $0 } }
        return result
    }

    private func finish(_ tracking: Tracking?) {
        let (first, by) = (UInt32(firstChapter.trimmingCharacters(in: .whitespaces)) ?? 0, parsedChapterOffset)
        if tracking != nil, let sheet, first != sheet.firstChapter || by != sheet.chapterOffset ?? 0 {
            app.core.showErrors { try $0.setChapterOffset(tracker: tracker, series: item.id, first: first, ahead: by) }
            app.linksChanged()
            // What counts as read and as new goes by it.
            app.librariesChanged()
        }
        if tracking != original { save(tracking) }
        dismiss()
    }
}

/// A date that can be missing, or lack its day. Opens the calendar below it.
private struct DateRow: View {
    let title: String
    @Binding var date: String?
    @State private var isOpen = false

    var body: some View {
        Button {
            withAnimation { isOpen.toggle() }
            if isOpen, date == nil { date = Dates.isoDate(.now) }
        } label: {
            LabeledContent(title, value: date.map(Dates.partial) ?? T.library.none).contentShape(.rect)
        }
        .buttonStyle(.plain)
        if isOpen {
            DatePicker(title, selection: Binding(get: { date.flatMap(Dates.parseDay) ?? .now }, set: { date = Dates.isoDate($0) }), in: ...Date.now, displayedComponents: .date)
                .datePickerStyle(.graphical).labelsHidden()
            Button(T.library.removeDate, role: .destructive) {
                withAnimation { isOpen = false }
                date = nil
            }
        }
    }
}

/// The user's own lists on the tracker.
private struct TrackerListsSheet: View {
    let sheet: TrackingDetails
    @Binding var picked: [String]
    @State private var name = ""
    @State private var isNaming = false
    @Environment(\.palette) private var palette

    var body: some View {
        ThemedList {
            SwiftUI.Section {
                ForEach(sheet.lists + picked.filter { !sheet.lists.contains($0) }, id: \.self) { list in
                    let isIn = picked.contains(list)
                    Button { toggle(list) } label: {
                        HStack {
                            Text(list).foregroundStyle(palette.text)
                            Spacer()
                            Image(systemName: isIn ? "checkmark.circle.fill" : "circle").foregroundStyle(isIn ? palette.primary : palette.muted.opacity(0.5))
                        }
                        .contentShape(.rect)
                    }
                    .buttonStyle(.plain)
                    .accessibilityAddTraits(isIn ? .isSelected : [])
                }
                Button(T.library.newList, systemImage: "plus") { isNaming = true }
            } footer: { Text(T.library.listsText(tracker: sheet.trackerName)) }
        }
        .navigationTitle(T.library.lists)
        .navigationBarTitleDisplayMode(.inline)
        .namePrompt(T.library.newList, isPresented: $isNaming, name: $name) { if !picked.contains($0) { toggle($0) } }
    }

    private func toggle(_ list: String) {
        if picked.contains(list) { picked.removeAll { $0 == list } } else { picked = sheet.options.oneList ? [list] : picked + [list] }
    }
}
