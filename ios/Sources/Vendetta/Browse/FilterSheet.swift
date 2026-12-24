import SwiftUI
import VendettaCore

/// Edits a copy; results change when the sheet is applied.
// parity: search.filters
struct FilterSheet: View {
    let available: [Filter]
    @Binding var filters: [String: FilterValue]
    /// Decides which others there are.
    private let leading: String?
    private let load: ([String: FilterValue]) async -> Void
    /// Makes a shelf of them, in the library.
    private let keep: (([String: FilterValue], String) -> Void)?
    @State private var isNaming = false
    @State private var name = ""
    @State private var draft: [String: FilterValue]
    @Environment(\.dismiss) private var dismiss
    @Environment(\.palette) private var palette

    init(available: [Filter], filters: Binding<[String: FilterValue]>, leading: String? = nil, keep: (([String: FilterValue], String) -> Void)? = nil,
         load: @escaping ([String: FilterValue]) async -> Void = { _ in }) {
        (self.available, self.leading, self.keep, self.load) = (available, leading, keep, load)
        _filters = filters
        _draft = State(initialValue: filters.wrappedValue)
    }

    var body: some View {
        NavigationStack {
            ThemedForm {
                ForEach(available, id: \.id) { filter in
                    row(filter)
                }
                if let keep {
                    SwiftUI.Section {
                        Button(T.filters.saveAsShelf, systemImage: "plus") { isNaming = true }.disabled(draft.isEmpty)
                    } footer: {
                        Text(T.filters.itStandsNextToYour)
                    }
                    .naming(T.filters.newShelf, isPresented: $isNaming, name: $name) { name in
                        keep(draft, name)
                        dismiss()
                    }
                }
            }
            .navigationTitle(T.filters.filters)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button(T.common.reset) { draft = [:] }.disabled(draft.isEmpty) }
                ToolbarItem(placement: .confirmationAction) {
                    Button(T.filters.apply) {
                        filters = draft
                        dismiss()
                    }
                    .fontWeight(.semibold)
                }
            }
        }
        .onChange(of: leading.flatMap { draft[$0] }) {
            draft = draft.filter { $0.key == leading }
            let wanted = draft
            Task { await load(wanted) }
        }
        .presentationDragIndicator(.visible)
    }

    @ViewBuilder private func row(_ filter: Filter) -> some View {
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
            RangeRow(title: title, low: low, high: high, value: $draft[id])
        case .multiSelect(let id, let title, let options, let canExclude):
            if options.count > 12 {
                NavigationLink {
                    OptionList(title: title, options: options, canExclude: canExclude, value: $draft[id])
                        .environment(\.palette, palette)
                } label: {
                    LabeledContent(title, value: filterSummary(value: draft[id]))
                }
            } else {
                VStack(alignment: .leading, spacing: 10) {
                    Text(title)
                    FlowLayout(spacing: 8) {
                        ForEach(options, id: \.id) { OptionChip(option: $0, canExclude: canExclude, value: $draft[id]) }
                    }
                }
                .padding(.vertical, 4)
            }
        }
    }
}

private struct RangeRow: View {
    let title: String
    let low: Double
    let high: Double
    @Binding var value: FilterValue?

    var body: some View {
        LabeledContent(title) {
            HStack(spacing: 8) {
                field(T.filters.from(name: title), low, bound(\.0) { ($0, bounds.1) })
                Text("–").accessibilityHidden(true)
                field(T.filters.to(name: title), high, bound(\.1) { (bounds.0, $0) })
            }
        }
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
            .multilineTextAlignment(.center)
            .frame(width: 64)
            .padding(.vertical, 6)
            .background(.quaternary.opacity(0.6), in: .rect(cornerRadius: 8))
    }
}

private struct OptionChip: View {
    let option: FilterOption
    let canExclude: Bool
    @Binding var value: FilterValue?
    @Environment(\.palette) private var palette

    var body: some View {
        let mark = filterMark(value: value, option: option.id)
        Button { value = markFilter(value: value, option: option.id, canExclude: canExclude) } label: {
            Text(option.title)
                .font(.footnote.weight(.semibold))
                .strikethrough(mark == .exclude)
                .foregroundStyle(mark == .off ? palette.text : palette.onPrimary)
                .padding(.horizontal, 12)
                .frame(minHeight: 34)
                .background(mark == .off ? palette.fill : mark == .include ? palette.primary : palette.named("destructive") ?? .red,
                            in: palette.control)
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(mark == .off ? [] : .isSelected)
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
                    if let name = group.name { Text(name) }
                }
            }
        }
        .searchable(text: $query, placement: .navigationBarDrawer(displayMode: .always))
        .navigationTitle(title)
        .navigationBarTitleDisplayMode(.inline)
        .toolbar { Button(T.common.clear) { value = nil }.disabled(value == nil) }
    }

    private func row(_ option: FilterOption) -> some View {
        let mark = filterMark(value: value, option: option.id)
        return Button { value = markFilter(value: value, option: option.id, canExclude: canExclude) } label: {
            HStack {
                Text(option.title).foregroundStyle(palette.text)
                Spacer()
                switch mark {
                case .off: Image(systemName: "circle").foregroundStyle(palette.muted.opacity(0.5))
                case .include: Image(systemName: "checkmark.circle.fill").foregroundStyle(palette.primary)
                case .exclude: Image(systemName: "minus.circle.fill").foregroundStyle(palette.named("destructive") ?? .red)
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
