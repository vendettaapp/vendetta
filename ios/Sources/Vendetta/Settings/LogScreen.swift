import SwiftUI
import VendettaCore

/// What the app did, newest first, to read or to give to someone who can help.
// parity: settings.log
struct LogScreen: View {
    private static let pageSize: UInt32 = 200
    /// What is shown. Any change reads the log again.
    private struct Query: Equatable {
        var showsOnlyProblems = false
        var area: LogArea?
        var search = ""
        var limit = LogScreen.pageSize
    }
    private struct SharedFile: Identifiable {
        let id = UUID()
        let url: URL
    }
    private struct Day: Identifiable {
        /// The start and a number, as a day comes twice if the clock was set back.
        let id: [Double]
        let start: Date
        var entries: [LogEntry]
    }
    @State private var query = Query()
    @State private var content: LogContent?
    @State private var selected: LogEntry?
    @State private var sharedFile: SharedFile?
    @State private var isClearing = false
    @State private var isSharingEverything = false
    /// New entries would move what is being read further down.
    @State private var isAtTop = true

    var body: some View {
        list
            .searchable(text: $query.search, placement: .navigationBarDrawer(displayMode: .always)).autocorrectionDisabled().textInputAutocapitalization(.never)
            .navigationTitle(T.settings.log)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItemGroup(placement: .topBarTrailing) {
                    filterMenu
                    Menu {
                        shareButtons
                        SwiftUI.Section { RemoveButton(T.log.clearLog) { isClearing = true } }
                    } label: { Label(T.common.options, systemImage: "ellipsis") }
                }
            }
            .sheet(item: $selected) { LogEntrySheet(entry: $0) }
            .sheet(item: $sharedFile) { ShareSheet(files: [$0.url]).presentationDetents([.medium, .large]) }
            .alert(T.log.clearLogQuestion, isPresented: $isClearing) {
                Button(T.log.clearLog, role: .destructive) { clearLog() }
                Button(T.common.cancel, role: .cancel) {}
            } message: { Text(T.log.clearLogText) }
            .alert(T.log.shareEverythingQuestion, isPresented: $isSharingEverything) {
                Button(T.log.shareEverything, role: .destructive) { share(.everything) }
                Button(T.common.cancel, role: .cancel) {}
            } message: { Text(T.log.shareEverythingText) }
            .onChange(of: query) { old, new in
                // Any other filter begins at the newest again.
                if old.limit == new.limit { (query.limit, isAtTop) = (Self.pageSize, true) }
            }
            .task(id: query) { await follow() }
    }

    private var list: some View {
        ThemedList {
            if let content {
                ForEach(days(content.entries)) { day in
                    SwiftUI.Section(Dates.day(day.entries[0].date)) {
                        ForEach(day.entries) { row($0) }
                    }
                }
            }
        }
        .overlay { placeholder }
    }
    private func row(_ entry: LogEntry) -> some View {
        Button { selected = entry } label: { LogRow(entry: entry) }
            .onAppear { appeared(entry) }
            .onDisappear { if entry.id == content?.entries.first?.id { isAtTop = false } }
    }
    @ViewBuilder private var placeholder: some View {
        if let content {
            if content.entries.isEmpty {
                let title = query.showsOnlyProblems && query.search.isEmpty ? T.log.noProblems : T.log.noEntriesFound
                ContentUnavailableView(title, systemImage: "text.alignleft", description: Text(T.log.noEntriesFoundText))
            }
        } else {
            ProgressView()
        }
    }

    private var filterMenu: some View {
        Menu {
            Toggle(T.log.problemsOnly, systemImage: "exclamationmark.triangle", isOn: $query.showsOnlyProblems)
            Picker(T.log.allAreas, selection: $query.area) {
                Text(T.log.allAreas).tag(LogArea?.none)
                ForEach(content?.areas ?? [], id: \.self) { Text(Texts.observed($0.label())).tag(LogArea?.some($0)) }
            }
            .pickerStyle(.inline).labelsHidden()
        } label: { Label(T.library.filter, systemImage: query.showsOnlyProblems || query.area != nil ? "line.3.horizontal.decrease.circle.fill" : "line.3.horizontal.decrease") }
    }

    /// The log would tell others what is read here, and with the details of requests even more. The safest is always the first.
    @ViewBuilder private var shareButtons: some View {
        let hasDetails = content?.hasPrivateDetails == true
        if content?.mentionsSeries == true || hasDetails {
            Button(T.settings.shareWithoutTitles, systemImage: "square.and.arrow.up") { share(.plain) }
            Button(hasDetails ? T.log.shareWithoutPrivateDetails : T.settings.shareWithTitles, systemImage: "square.and.arrow.up") { share(.withTitles) }
            if hasDetails { Button(T.log.shareEverything, systemImage: "exclamationmark.triangle") { isSharingEverything = true } }
        } else {
            Button(T.everything.share, systemImage: "square.and.arrow.up") { share(.plain) }
        }
    }
    private func share(_ sharing: LogSharing) {
        Task { sharedFile = await Logbook.file(sharing).map { SharedFile(url: $0) } }
    }

    private func appeared(_ entry: LogEntry) {
        guard let content else { return }
        if entry.id == content.entries.first?.id { isAtTop = true }
        if entry.id == content.entries.last?.id, content.hasMore { query.limit += Self.pageSize }
    }
    private func days(_ entries: [LogEntry]) -> [Day] {
        entries.reduce(into: []) { days, entry in
            let start = Calendar.current.startOfDay(for: entry.date)
            if days.last?.start == start { days[days.count - 1].entries.append(entry) } else { days.append(Day(id: [start.timeIntervalSince1970, Double(days.count { $0.start == start })], start: start, entries: [entry])) }
        }
    }

    /// Reads the log, and again whenever something was added.
    private func follow() async {
        var known: UInt64?
        while !Task.isCancelled {
            let revision = logRevision()
            if known == nil || revision != known && isAtTop {
                let new = await Self.read(LogFilter(showsOnlyProblems: query.showsOnlyProblems, area: query.area, search: query.search, limit: query.limit))
                guard !Task.isCancelled else { return }
                (content, known) = (new, revision)
            }
            try? await Task.sleep(for: .seconds(1))
        }
    }
    @concurrent
    nonisolated private static func read(_ filter: LogFilter) async -> LogContent { readLog(filter: filter) }
}

extension LogEntry: Identifiable {}

private extension LogEntry {
    var date: Date { Date(timeIntervalSince1970: TimeInterval(timestamp) / 1000) }
    var time: String { date.text(date: .omitted, time: .standard) }
    /// The time, the area, how serious it is, and how often it happened.
    var heading: String {
        let level: String? = switch level {
        case .problem: T.log.problem
        case .warning: T.log.warning
        case .detail: T.log.detail
        case .normal: nil
        }
        let last = Date(timeIntervalSince1970: TimeInterval(lastTimestamp) / 1000).text(date: .omitted, time: .standard)
        return [time, Texts.observed(area.label()), level, count > 1 ? T.log.repeated(Int(count), time: last) : nil].compactMap(\.self).joined(separator: " · ")
    }
}

private struct LogRow: View {
    let entry: LogEntry
    @Environment(\.palette) private var palette

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: Sizes.gap) {
            Group {
                switch entry.level {
                case .problem: Image(systemName: "exclamationmark.octagon.fill").foregroundStyle(.red)
                case .warning: Image(systemName: "exclamationmark.triangle.fill").foregroundStyle(.orange)
                case .normal, .detail: Image(systemName: "power").foregroundStyle(palette.muted).opacity(entry.isStart ? 1 : 0)
                }
            }
            .font(.footnote).frame(width: 20).accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {
                Text(entry.heading).font(.caption).foregroundStyle(palette.muted)
                Text(entry.text).font(.footnote).foregroundStyle(palette.text).lineLimit(4).multilineTextAlignment(.leading)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .accessibilityElement(children: .combine)
    }
}

/// All of an entry, to read and copy.
private struct LogEntrySheet: View {
    let entry: LogEntry
    @Environment(\.palette) private var palette
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 12) {
                    Text(entry.heading).font(.footnote).foregroundStyle(.secondary)
                    Text(entry.text).font(.footnote.monospaced()).textSelection(.enabled)
                    if entry.hasPrivateDetails { Label(T.log.hasPrivateDetails, systemImage: "exclamationmark.triangle").font(.footnote).foregroundStyle(.secondary) }
                }
                .frame(maxWidth: .infinity, alignment: .leading).padding(20)
            }
            .themedBackground(palette)
            .navigationTitle(entry.date.text(date: .abbreviated, time: .omitted))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarLeading) { Button(T.common.copy, systemImage: "doc.on.doc") { UIPasteboard.general.string = "\(entry.heading)\n\(entry.text)" } }
                ToolbarItem(placement: .confirmationAction) { Button(T.common.done) { dismiss() } }
            }
        }
        .presentationDetents([.medium, .large])
    }
}
