import SwiftUI
import VendettaCore
import WebKit

// parity: settings.storage
struct StorageSettings: View {
    @Environment(AppSettings.self) private var settings
    /// In bytes, by row.
    @State private var sizes: [Kind: Int] = [:]
    @State private var confirmsWebsites = false
    @Environment(AppModel.self) private var app

    private enum Kind: CaseIterable {
        case pages, covers, answers
        var name: String {
            switch self {
            case .pages: T.settings.chapterPages
            case .covers: T.settings.covers
            case .answers: T.settings.listsAndSeries
            }
        }
    }

    var body: some View {
        @Bindable var settings = settings
        ThemedForm {
            SwiftUI.Section {
                ForEach(Kind.allCases, id: \.self) { kind in
                    HStack {
                        Text(kind.name)
                        Spacer()
                        Text(sizes[kind].map(Self.size) ?? "…").foregroundStyle(.secondary).monospacedDigit()
                        Button(T.common.clear) { clear(kind) }.buttonStyle(.bordered).buttonBorderShape(.capsule).controlSize(.small)
                            .disabled((sizes[kind] ?? 0) == 0)
                            .accessibilityLabel(T.settings.clearKind(name: kind.name))
                    }
                }
            } footer: {
                Text(T.settings.keptSoThatThingsOpen)
            }
            SwiftUI.Section {
                Picker(T.settings.keepPagesUpTo, selection: $settings.options.pageLimit) {
                    ForEach([100, 250, 500, 1000, 2000, 5000], id: \.self) { Text(Self.size($0 << 20)).tag(UInt64($0) << 20) }
                }
            }
            SwiftUI.Section {
                Button(T.settings.clearWebsiteData, role: .destructive) { confirmsWebsites = true }
                    .confirmationDialog(T.settings.clearWebsiteData2, isPresented: $confirmsWebsites, titleVisibility: .visible) {
                        Button(T.common.clear, role: .destructive) { Task { await Self.clearWebsites() } }
                    }
            } footer: {
                Text(T.settings.cookiesAndAnsweredChecksOf)
            }
        }
        .navigationTitle(T.settings.storage)
        .navigationBarTitleDisplayMode(.inline)
        .task { await measure() }
    }

    private func measure() async {
        sizes[.pages] = await PageStore.kept()
        sizes[.covers] = await ImageLoader.shared.kept
        sizes[.answers] = Int((try? await app.core.away { try $0.cacheSize() }) ?? 0)
    }
    private func clear(_ kind: Kind) {
        Task {
            switch kind {
            case .pages: await PageStore.trim(to: 0)
            case .covers: await ImageLoader.shared.clear()
            case .answers: do { try await app.core.away { try $0.clearCache() } } catch { error.core.tell() }
            }
            await measure()
            // Files that are still being written are gone a moment later.
            if kind == .covers { sizes[.covers] = 0 }
        }
    }
    private static func clearWebsites() async {
        HTTPCookieStorage.shared.removeCookies(since: .distantPast)
        Clearance.forgetAll()
        await WKWebsiteDataStore.default().removeData(ofTypes: WKWebsiteDataStore.allWebsiteDataTypes(), modifiedSince: .distantPast)
    }
    static func size(_ bytes: Int) -> String { bytes.formatted(.byteCount(style: .memory).locale(Texts.locale)) }
}
