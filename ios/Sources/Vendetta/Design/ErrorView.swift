import SwiftUI
import VendettaCore

/// Above something older that still shows because the new one didn't come. Without it the user would think that nothing is new.
// parity: page.old
struct OutdatedNotice: View {
    let error: CoreError
    let loadedAt: Date?
    /// What to say instead of the reason alone.
    var text: String?
    let retry: () async -> Void
    @State private var recoverySheet: AppSheet?
    @Environment(\.palette) private var palette

    var body: some View {
        let said = describeError(error: error)
        LabelValueLayout(spacing: Sizes.gap) {
            Text(text ?? loadedAt.map { T.failures.lastLoaded(date: Dates.age($0), reason: said.summary) } ?? said.summary).font(.footnote).foregroundStyle(palette.muted).lines(3).frame(maxWidth: .infinity, alignment: .leading)
            if let step = said.suggestedAction {
                Button {
                    guard let check = error.check else { return recoverySheet = step.target.take() }
                    Task {
                        await SiteCheck.shared.open(check)
                        await retry()
                    }
                } label: { Text(step.label).font(.footnote.weight(.semibold)).foregroundStyle(palette.text).expandHitArea(18) }
                    .buttonStyle(.plain)
            }
        }
        .padding(.horizontal, Sizes.margin)
        .sheet(item: $recoverySheet) { StartSheet(sheet: $0) }
    }
}

struct ErrorView: View {
    let error: CoreError
    var compact = false
    let retry: () async -> Void
    @State private var isBusy = false
    @State private var recoverySheet: AppSheet?
    @Environment(\.palette) private var palette

    var body: some View {
        let said = describeError(error: error)
        // Nothing went wrong, and trying again wouldn't help.
        let isNew = if case .NoSources = error { true } else { false }
        VStack(spacing: 8) {
            // As large as the messages of empty screens.
            if !compact { Image(systemName: said.isConnectionProblem ? "wifi.exclamationmark" : isNew ? "magnifyingglass" : "exclamationmark.triangle").font(.system(size: 44)).foregroundStyle(palette.muted) }
            Text(said.title).font(compact ? .headline : .title3.bold()).foregroundStyle(palette.text).multilineTextAlignment(.center)
            if !said.text.isEmpty { Text(said.text).font(compact ? .subheadline : .body).foregroundStyle(palette.muted).multilineTextAlignment(.center) }
            FlowLayout(spacing: 8, isCentered: true) {
                // A check is what stands in the way, so there is nothing else to do.
                if !isNew {
                    PillButton(title: isBusy ? T.page.trying : error.check == nil ? T.common.tryAgain : T.common.openCheck) {
                        Task {
                            isBusy = true
                            await SiteCheck.shared.open(error.check)
                            await retry()
                            isBusy = false
                        }
                    }
                    .disabled(isBusy)
                }
                if error.check == nil, let step = said.suggestedAction { PillButton(title: step.label) { recoverySheet = step.target.take() } }
            }
            .padding(.top, 4)
        }
        .padding(24)
        .readableInCenter()
        .sheet(item: $recoverySheet) { StartSheet(sheet: $0) }
    }
}

extension RecoveryTarget {
    /// Goes there. What opens as a sheet of the app comes back to the screen that showed it.
    @MainActor func take() -> AppSheet? {
        switch self {
        case .challenge(let address):
            Task {
                await SiteCheck.shared.open(URL(string: address))
                AppModel.shared?.downloads.retrySources()
            }
        case .website(let address): URL(string: address).map(SourceWebsite.open)
        case .sources: return .sources
        case .server(let id): return .server(id)
        case .systemSettings: Browser.openSystemSettings()
        case .downloads: return .downloads
        case .matureContentSetting: return .matureContentSetting
        }
        return nil
    }
}
