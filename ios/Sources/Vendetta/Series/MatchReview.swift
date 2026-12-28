import SwiftUI
import VendettaCore

/// A series from one place that has to be found in another.
struct MatchRow {
    let id: String
    let title: String
    let cover: String?
    let detail: String
}
struct MatchOption<Value> {
    let id: String
    let title: String
    let cover: String?
    let detail: String
    let value: Value
}
struct MatchResult<Value> {
    /// The first one is it.
    let isCertain: Bool
    let options: [MatchOption<Value>]
}

/// Looks up many series, and lets the user check what isn't certain before anything changes.
struct MatchReview<Value>: View {
    let title: String
    /// "Import" or "Move".
    let confirmLabel: String
    /// Asks whether to do it with this many.
    let confirmationText: (Int) -> String
    let from: String
    let to: String
    let rows: [MatchRow]
    let findMatch: (String) async throws -> MatchResult<Value>
    let search: (String) async throws -> [MatchOption<Value>]
    /// What to know before agreeing.
    let warning: String
    let finish: @MainActor ([String: Value]) async throws -> Void

    @State private var results: [String: MatchResult<Value>] = [:]
    /// Without one it stays out.
    @State private var selections: [String: MatchOption<Value>] = [:]
    @State private var error: CoreError?
    @State private var retryCount = 0
    @State private var showsConfirmation = false
    @State private var isFinishing = false
    @State private var failure: CoreError?
    @Environment(\.dismiss) private var dismiss

    private var isSearching: Bool { results.count < rows.count }
    /// What was picked for more than one of them, which is seldom right.
    private var duplicates: Set<String?> { Set(Dictionary(grouping: selections.values, by: \.id).filter { $1.count > 1 }.keys) }

    var body: some View {
        NavigationStack {
            ThemedList {
                if isSearching { progress }
                section(T.matching.checkThese, rows.filter { selections[$0.id] == nil && results[$0.id]?.options.isEmpty == false })
                section(T.matching.notFound, rows.filter { selections[$0.id] == nil && results[$0.id]?.options.isEmpty == true })
                let duplicates = duplicates
                section(T.matching.sameOneTwice, rows.filter { duplicates.contains(selections[$0.id]?.id) })
                section(T.matching.found, rows.filter { selections[$0.id] != nil && !duplicates.contains(selections[$0.id]?.id) })
            }
            .navigationTitle(title)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button(T.common.cancel) { dismiss() }.disabled(isFinishing) }
                ToolbarItem(placement: .confirmationAction) {
                    if isFinishing { ProgressView() } else { Button(confirmLabel) { showsConfirmation = true }.disabled(isSearching || selections.isEmpty) }
                }
            }
            .alert(confirmationText(selections.count), isPresented: $showsConfirmation) {
                Button(confirmLabel) { confirm() }
                Button(T.common.cancel, role: .cancel) {}
            } message: {
                let left = rows.count - selections.count
                Text(Texts.joinSentences(left > 0 ? T.matching.stayOut(left) : nil, warning))
            }
        }
        .interactiveDismissDisabled()
        .alert(for: $failure)
        .task(id: retryCount) { await findMatches() }
    }

    private var progress: some View {
        SwiftUI.Section {
            VStack(alignment: .leading, spacing: 8) {
                ProgressView(value: Double(results.count), total: Double(max(rows.count, 1)))
                Text(T.matching.progress(name: to, number: results.count, total: rows.count)).font(.footnote).foregroundStyle(.secondary).monospacedDigit()
            }
            .padding(.vertical, 4)
            if let error {
                Text(error.short).font(.footnote).foregroundStyle(.secondary)
                Button(error.check == nil ? T.common.tryAgain : T.common.openCheck) {
                    Task {
                        await SiteCheck.shared.open(error.check)
                        retryCount += 1
                    }
                }
            }
        }
    }

    @ViewBuilder
    private func section(_ title: String, _ rows: [MatchRow]) -> some View {
        if !rows.isEmpty {
            SwiftUI.Section("\(title) · \(rows.count)") {
                ForEach(rows, id: \.id) { row in
                    NavigationLink {
                        MatchChoice(row: row, from: from, to: to, options: results[row.id]?.options ?? [], search: search,
                                    pick: Binding(get: { selections[row.id] }, set: { selections[row.id] = $0 }))
                    } label: {
                        let pick = selections[row.id]
                        MatchLine(cover: pick?.cover ?? row.cover, title: pick?.title ?? row.title, detail: row.detail)
                    }
                }
            }
        }
    }

    private func findMatches() async {
        error = nil
        let left = rows.map(\.id).filter { results[$0] == nil }
        // A few side by side.
        async let a: Void = findMatches(every: left, from: 0)
        async let b: Void = findMatches(every: left, from: 1)
        async let c: Void = findMatches(every: left, from: 2)
        _ = await (a, b, c)
    }
    private func findMatches(every ids: [String], from start: Int) async {
        for id in stride(from: start, to: ids.count, by: 3).map({ ids[$0] }) {
            guard error == nil, !Task.isCancelled else { return }
            do {
                let answer = try await findMatch(id)
                withAnimation {
                    results[id] = answer
                    if answer.isCertain { selections[id] = answer.options.first }
                }
            } catch {
                if error.isCancellation { return }
                // One that can't be looked up shouldn't hold up the others. It can still be searched for.
                if describeError(error: error.core).isItemSpecific { withAnimation { results[id] = MatchResult(isCertain: false, options: []) } } else { self.error = error.core }
            }
        }
    }

    private func confirm() {
        isFinishing = true
        Task {
            do {
                try await finish(selections.mapValues(\.value))
                dismiss()
            } catch { failure = error.core }
            isFinishing = false
        }
    }
}

/// Which one it is.
struct MatchChoice<Value>: View {
    let row: MatchRow
    let from: String
    let to: String
    let options: [MatchOption<Value>]
    var removal = T.matching.leaveThisOneOut
    let search: (String) async throws -> [MatchOption<Value>]
    @Binding var pick: MatchOption<Value>?

    @State private var query = ""
    @State private var results: [MatchOption<Value>]?
    @State private var error: CoreError?
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        let shown = results ?? options
        ThemedList {
            SwiftUI.Section(T.matching.inPlace(name: from)) { MatchLine(cover: row.cover, title: row.title, detail: row.detail) }
            SwiftUI.Section(T.matching.onPlace(name: to)) {
                if let error { Text(error.short).font(.footnote).foregroundStyle(.secondary) }
                if shown.isEmpty, error == nil { Text(T.matching.nothingFoundSearchForAnother).foregroundStyle(.secondary) }
                ForEach(shown, id: \.id) { option in
                    Button {
                        pick = option
                        dismiss()
                    } label: {
                        HStack {
                            MatchLine(cover: option.cover, title: option.title, detail: option.detail)
                            Spacer(minLength: 0)
                            if pick?.id == option.id { Image(systemName: "checkmark").fontWeight(.semibold).foregroundStyle(.tint).accessibilityLabel(T.matching.chosen) }
                        }
                    }
                    .foregroundStyle(Color.primary)
                }
            }
            if pick != nil {
                Button(removal, role: .destructive) {
                    pick = nil
                    dismiss()
                }
            }
        }
        .navigationTitle(T.matching.whichOneIsIt)
        .navigationBarTitleDisplayMode(.inline)
        .searchable(text: $query, placement: .navigationBarDrawer(displayMode: .always), prompt: T.matching.search(name: to))
        .task(id: query) {
            guard !query.isEmpty else { return results = nil }
            try? await Task.sleep(for: .milliseconds(400))
            guard !Task.isCancelled else { return }
            do {
                results = try await search(query)
                error = nil
            } catch { if !error.isCancellation { self.error = error.core } }
        }
    }
}

private struct MatchLine: View {
    let cover: String?
    let title: String
    let detail: String

    var body: some View {
        HStack(spacing: Sizes.gap) {
            Cover(url: cover, width: Sizes.cover)
            VStack(alignment: .leading, spacing: Sizes.lines) {
                Text(title).font(.subheadline.weight(.semibold)).lineLimit(2)
                if !detail.isEmpty { Text(detail).font(.footnote).foregroundStyle(.secondary).lineLimit(2) }
            }
            .multilineTextAlignment(.leading)
        }
        .accessibilityElement(children: .combine)
    }
}
