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
struct MatchAnswer<Value> {
    /// The first one is it.
    let isCertain: Bool
    let options: [MatchOption<Value>]
}

/// Looks up many series, and lets the reader check what isn't certain before anything changes.
struct MatchReview<Value>: View {
    let title: String
    /// "Import" or "Move".
    let verb: String
    /// Asks whether to do it with this many.
    let question: (Int) -> String
    let from: String
    let to: String
    let rows: [MatchRow]
    let look: (String) async throws -> MatchAnswer<Value>
    let search: (String) async throws -> [MatchOption<Value>]
    /// What to know before agreeing.
    let note: String
    let finish: @MainActor ([String: Value]) async throws -> Void

    @State private var answers: [String: MatchAnswer<Value>] = [:]
    /// Without one it stays out.
    @State private var picks: [String: MatchOption<Value>] = [:]
    @State private var error: CoreError?
    @State private var attempt = 0
    @State private var asks = false
    @State private var isFinishing = false
    @State private var failure: CoreError?
    @Environment(\.dismiss) private var dismiss

    private var isLooking: Bool { answers.count < rows.count }

    var body: some View {
        NavigationStack {
            ThemedList {
                if isLooking { progress }
                section(T.matching.checkThese, rows.filter { picks[$0.id] == nil && answers[$0.id]?.options.isEmpty == false })
                section(T.matching.notFound, rows.filter { picks[$0.id] == nil && answers[$0.id]?.options.isEmpty == true })
                section(T.matching.found, rows.filter { picks[$0.id] != nil })
            }
            .navigationTitle(title)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button(T.common.cancel) { dismiss() }.disabled(isFinishing) }
                ToolbarItem(placement: .confirmationAction) {
                    if isFinishing { ProgressView() } else { Button(verb) { asks = true }.disabled(isLooking || picks.isEmpty) }
                }
            }
            .confirmationDialog(question(picks.count), isPresented: $asks, titleVisibility: .visible) {
                Button(verb) { agree() }
            } message: {
                let left = rows.count - picks.count
                Text(Texts.sentences(left > 0 ? T.matching.stayOut(left) : nil, note))
            }
        }
        .interactiveDismissDisabled()
        .alert(for: $failure)
        .task(id: attempt) { await lookUp() }
    }

    private var progress: some View {
        SwiftUI.Section {
            VStack(alignment: .leading, spacing: 8) {
                ProgressView(value: Double(answers.count), total: Double(max(rows.count, 1)))
                Text(T.matching.progress(name: to, number: answers.count, total: rows.count)).font(.footnote).foregroundStyle(.secondary).monospacedDigit()
            }
            .padding(.vertical, 4)
            if let error {
                Text(error.detail).font(.footnote).foregroundStyle(.secondary)
                Button(error.check == nil ? T.common.tryAgain : T.common.openCheck) {
                    SiteCheck.shared.allow(error.check)
                    attempt += 1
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
                        MatchChoice(row: row, from: from, to: to, options: answers[row.id]?.options ?? [], search: search,
                                    pick: Binding(get: { picks[row.id] }, set: { picks[row.id] = $0 }))
                    } label: {
                        let pick = picks[row.id]
                        MatchLine(cover: pick?.cover ?? row.cover, title: pick?.title ?? row.title, detail: row.detail)
                    }
                }
            }
        }
    }

    private func lookUp() async {
        error = nil
        let left = rows.map(\.id).filter { answers[$0] == nil }
        // A few side by side.
        async let a: Void = lookUp(every: left, from: 0)
        async let b: Void = lookUp(every: left, from: 1)
        async let c: Void = lookUp(every: left, from: 2)
        _ = await (a, b, c)
    }
    private func lookUp(every ids: [String], from start: Int) async {
        for id in stride(from: start, to: ids.count, by: 3).map({ ids[$0] }) {
            guard error == nil, !Task.isCancelled else { return }
            do {
                let answer = try await look(id)
                withAnimation {
                    answers[id] = answer
                    if answer.isCertain { picks[id] = answer.options.first }
                }
            } catch {
                if error.isCancellation { return }
                // One that can't be looked up shouldn't hold up the others. It can still be searched for.
                switch error.core {
                case .Http, .Plugin, .Internal: withAnimation { answers[id] = MatchAnswer(isCertain: false, options: []) }
                default: self.error = error.core
                }
            }
        }
    }

    private func agree() {
        isFinishing = true
        Task {
            do {
                try await finish(picks.mapValues(\.value))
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
    @State private var found: [MatchOption<Value>]?
    @State private var error: CoreError?
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        let shown = found ?? options
        ThemedList {
            SwiftUI.Section(T.matching.inPlace(name: from)) { MatchLine(cover: row.cover, title: row.title, detail: row.detail) }
            SwiftUI.Section(T.matching.onPlace(name: to)) {
                if let error { Text(error.detail).font(.footnote).foregroundStyle(.secondary) }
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
            guard !query.isEmpty else { return found = nil }
            try? await Task.sleep(for: .milliseconds(400))
            guard !Task.isCancelled else { return }
            do {
                found = try await search(query)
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
