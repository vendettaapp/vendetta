import SwiftUI
import VendettaCore

/// Edits a copy; results change when the sheet is applied.
// parity: search.filters
struct FilterSheet: View {
    let available: [Filter]
    @Binding var filters: [String: FilterValue]
    /// The filter that decides which other filters there are.
    private let leading: String?
    private let load: ([String: FilterValue]) async -> Void
    /// The shelf that the filters are saved in. `filters` are others that the user tries on it, or none.
    private let shelf: SavedLibraryFilter?
    /// Saves the filters as a new shelf of the library, or without a name in `shelf`. Returns whether that worked, as another shelf may have the name.
    private let saveFilter: (([String: FilterValue], String?) -> Bool)?
    /// How many series match the filters, if that is known without a request.
    private let count: (([String: FilterValue]) async -> Int?)?
    @State private var matchingCount: Int?
    @State private var isNaming = false
    /// The filter whose number is being written.
    @State private var asked: String?
    @State private var name = ""
    @State private var draft: [String: FilterValue]
    @Environment(\.dismiss) private var dismiss
    @Environment(\.palette) private var palette

    init(available: [Filter], filters: Binding<[String: FilterValue]>, leading: String? = nil, shelf: SavedLibraryFilter? = nil, saveFilter: (([String: FilterValue], String?) -> Bool)? = nil, count: (([String: FilterValue]) async -> Int?)? = nil,
         load: @escaping ([String: FilterValue]) async -> Void = { _ in }) {
        (self.available, self.leading, self.shelf, self.saveFilter, self.count, self.load) = (available, leading, shelf, saveFilter, count, load)
        _filters = filters
        _draft = State(initialValue: filters.wrappedValue.isEmpty ? shelf?.filters ?? [:] : filters.wrappedValue)
    }

    var body: some View {
        NavigationStack {
            ScrollViewReader { place in
                ThemedForm {
                    ForEach(available, id: \.id) { filter in
                        row(filter) { isWriting in asked = isWriting ? filter.id : nil }
                    }
                    if let saveFilter {
                        SwiftUI.Section {
                            if let shelf {
                                saveButton(T.filters.saveToShelf(shelf: shelf.name), "checkmark", isOn: isChanged && !draft.isEmpty) {
                                    if saveFilter(draft, nil) { dismiss() }
                                }
                            }
                            saveButton(T.filters.saveAsShelf, "plus", isOn: !draft.isEmpty) { isNaming = true }
                        } footer: {
                            Text(shelf == nil ? T.filters.itStandsNextToYour : T.filters.shelfKeepsFilters).muted()
                        }
                        .namePrompt(T.filters.newShelf, isPresented: $isNaming, name: $name) { name in
                            if saveFilter(draft, name) { dismiss() }
                        }
                    }
                }
                .scrollDismissesKeyboard(.interactively)
                .task(id: asked) {
                    guard let asked else { return }
                    // The keyboard covers half of the fields. It has to be there first.
                    try? await Task.sleep(for: .seconds(0.4))
                    if !Task.isCancelled { withAnimation(.snappy) { place.scrollTo(asked, anchor: .center) } }
                }
            }
            .navigationTitle(T.filters.filters)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button(T.common.reset) { draft = start }.disabled(!isChanged) }
                ToolbarItem(placement: .confirmationAction) {
                    Button(matchingCount.map { T.filters.showCount($0) } ?? T.filters.apply) {
                        filters = shelf != nil && !isChanged ? [:] : draft
                        dismiss()
                    }
                    .fontWeight(.semibold)
                }
            }
        }
        .task(id: draft) {
            let now = await count?(draft)
            if !Task.isCancelled { matchingCount = now }
        }
        .onChange(of: leading.flatMap { draft[$0] }) {
            draft = draft.filter { $0.key == leading }
            let wanted = draft
            Task { await load(wanted) }
        }
        // parity: sources.late-filters
        .task(id: leading.flatMap { draft[$0] }) {
            // Some sources only know all of their filters once their site has answered.
            guard let leading, draft[leading] != nil else { return }
            for seconds in [2, 4] {
                guard (try? await Task.sleep(for: .seconds(seconds))) != nil else { return }
                await load(draft)
            }
        }
        .presentationDragIndicator(.visible)
    }

    /// What "Reset" goes back to.
    private var start: [String: FilterValue] { shelf?.filters ?? [:] }
    private var isChanged: Bool { draft != start }

    /// The system leaves the text of a disabled button in a list as dark as the others.
    private func saveButton(_ title: String, _ symbol: String, isOn: Bool, action: @escaping () -> Void) -> some View {
        Button(title, systemImage: symbol, action: action).disabled(!isOn).opacity(isOn ? 1 : 0.4)
    }

    @ViewBuilder private func row(_ filter: Filter, writes: @escaping (Bool) -> Void) -> some View {
        switch filter {
        case .note(let text): Text(text).font(.footnote).foregroundStyle(palette.muted)
        case .text(let id, let title):
            TextField(title, text: Binding {
                if case .text(let value)? = draft[id] { value } else { "" }
            } set: { draft[id] = $0.isEmpty ? nil : .text(value: $0) })
        case .toggle(let id, let title):
            Toggle(title, isOn: Binding { draft[id] == .toggle(value: true) } set: { draft[id] = $0 ? .toggle(value: true) : nil })
        case .select(let id, let title, let options):
            Picker(title, selection: Binding {
                if case .select(let value)? = draft[id] { value } else { options.first?.id ?? "" }
            } set: { draft[id] = $0 == options.first?.id ? nil : .select(value: $0) }) {
                ForEach(options, id: \.id) { Text($0.title).tag($0.id) }
            }
        case .range(let id, let title, let low, let high, _):
            RangeRow(title: title, minimum: low, maximum: high, value: $draft[id], writes: writes)
        case .multiSelect(let id, let title, let options, let canExclude):
            if options.count > 12 {
                NavigationLink {
                    OptionList(title: title, options: options, canExclude: canExclude, value: $draft[id])
                        .environment(\.palette, palette)
                } label: {
                    LabeledContent(title, value: filterSummary(value: draft[id]))
                }
            } else {
                OptionChips(title: title, options: options, canExclude: canExclude, value: $draft[id])
            }
        }
    }
}

private struct RangeRow: View {
    let title: String
    let minimum: Double
    let maximum: Double
    @Binding var value: FilterValue?
    /// Called when somebody begins or stops to write in one of the fields.
    let writes: (Bool) -> Void
    @FocusState private var isWriting: Bool

    var body: some View {
        LabeledContent(title) {
            HStack(spacing: 8) {
                field(T.filters.from(name: title), minimum, bound(\.0) { ($0, bounds.1) })
                Text("–").accessibilityHidden(true)
                field(T.filters.to(name: title), maximum, bound(\.1) { (bounds.0, $0) })
            }
        }
        .onChange(of: isWriting) { writes(isWriting) }
    }

    private var bounds: (Double?, Double?) {
        if case .range(let min, let max)? = value { (min, max) } else { (nil, nil) }
    }
    private func bound(_ get: @escaping ((Double?, Double?)) -> Double?,
                       _ set: @escaping (Double?) -> (Double?, Double?)) -> Binding<Double?> {
        Binding { get(bounds) } set: {
            let new = set($0)
            value = new.0 == nil && new.1 == nil ? nil : .range(min: new.0, max: new.1)
        }
    }
    private func field(_ label: String, _ limit: Double, _ number: Binding<Double?>) -> some View {
        TextField(label, value: number, format: .number.grouping(.never), prompt: Text(limit, format: .number.grouping(.never)))
            .keyboardType(.decimalPad)
            .focused($isWriting)
            .multilineTextAlignment(.center)
            .frame(width: 64)
            .padding(.vertical, 6)
            .background(.quaternary.opacity(0.6), in: .rect(cornerRadius: 8))
    }
}

/// Options to include, or to exclude with a second tap.
struct OptionChips: View {
    let title: String
    let options: [FilterOption]
    let canExclude: Bool
    @Binding var value: FilterValue?

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text(title)
            FlowLayout(spacing: 8) {
                ForEach(options, id: \.id) { OptionChip(option: $0, canExclude: canExclude, value: $value) }
            }
        }
        .padding(.vertical, 4)
    }
}

private struct OptionChip: View {
    let option: FilterOption
    let canExclude: Bool
    @Binding var value: FilterValue?
    @Environment(\.palette) private var palette

    var body: some View {
        let mark = filterOptionState(value: value, option: option.id)
        Button { value = toggleFilterOption(value: value, option: option.id, canExclude: canExclude) } label: {
            Text(option.title)
                .font(.footnote.weight(.semibold))
                .lineLimit(1)
                .strikethrough(mark == .exclude)
                .foregroundStyle(mark == .off ? palette.text : palette.onPrimary)
                .padding(.horizontal, 12)
                .frame(minHeight: 34)
                .background(mark == .off ? palette.fill : mark == .include ? palette.primary : palette.colorNamed("destructive") ?? .red,
                            in: palette.control)
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(mark == .off ? [] : .isSelected)
        .accessibilityValue(mark.label)
    }
}

private extension FilterOptionState {
    var label: String {
        switch self {
        case .off: ""
        case .include: T.filters.included2
        case .exclude: T.filters.excluded2
        }
    }
}

private struct OptionList: View {
    let title: String
    let options: [FilterOption]
    let canExclude: Bool
    @Binding var value: FilterValue?
    @State private var query = ""
    @Environment(\.palette) private var palette

    var body: some View {
        let shown = query.isEmpty ? options : options.filter { $0.title.localizedCaseInsensitiveContains(query) }
        let groups = shown.reduce(into: [(name: String?, options: [FilterOption])]()) { groups, option in
            if groups.last?.name == option.group, !groups.isEmpty {
                groups[groups.count - 1].options.append(option)
            } else {
                groups.append((option.group, [option]))
            }
        }
        ThemedList {
            ForEach(Array(groups.enumerated()), id: \.offset) { _, group in
                SwiftUI.Section {
                    ForEach(group.options, id: \.id) { row($0) }
                } header: {
                    if let name = group.name { Text(name).muted() }
                }
            }
        }
        .searchable(text: $query, placement: .navigationBarDrawer(displayMode: .always))
        .navigationTitle(title)
        .navigationBarTitleDisplayMode(.inline)
        .toolbar { Button(T.common.clear) { value = nil }.disabled(value == nil) }
    }

    private func row(_ option: FilterOption) -> some View {
        let mark = filterOptionState(value: value, option: option.id)
        return Button { value = toggleFilterOption(value: value, option: option.id, canExclude: canExclude) } label: {
            HStack {
                Text(option.title).foregroundStyle(palette.text)
                Spacer()
                switch mark {
                case .off: Image(systemName: "circle").foregroundStyle(palette.muted.opacity(0.5))
                case .include: Image(systemName: "checkmark.circle.fill").foregroundStyle(palette.mark)
                case .exclude: Image(systemName: "minus.circle.fill").foregroundStyle(palette.colorNamed("destructive") ?? .red)
                }
            }
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityValue(mark == .include ? T.filters.included2 : mark == .exclude ? T.filters.excluded2 : "")
    }
}

extension Filter {
    var id: String {
        switch self {
        case .text(let id, _), .select(let id, _, _), .multiSelect(let id, _, _, _), .toggle(let id, _), .range(let id, _, _, _, _): id
        case .note(let text): text
        }
    }
}
