import os
import SwiftUI
import VendettaCore

extension AccountImporterInfo: Identifiable {}

/// Loads the library of the user's account on a website or in another app, and then shows it like the backup of another app.
// parity: backup.account-import
struct AccountImport: View {
    let importer: AccountImporterInfo
    let tracker: Tracker
    /// See `ImportScreen`.
    let done: (String, [String]) -> Void
    @Environment(AppModel.self) private var app
    @Environment(\.dismiss) private var dismiss
    @State private var file: ImportFile?
    @State private var showsSignIn = true
    /// What was typed into each field, by its label.
    @State private var typed: [String: String] = [:]
    @State private var isSigningIn = false
    /// While it is there, the library is loading.
    @State private var loading: LoadingObserver?
    /// The total is 0 until it is known.
    @State private var progress = (loaded: 0, total: 0)
    @State private var error: CoreError?

    var body: some View {
        if let file {
            ImportScreen(file: file, tracker: tracker, done: done)
        } else {
            NavigationStack {
                ThemedForm {
                    if loading != nil {
                        loadingProgress
                    } else if showsSignIn {
                        SwiftUI.Section { Text(importer.explanation) }
                        if !importer.steps.isEmpty || importer.link != nil { access }
                        signIn
                    } else {
                        interrupted
                    }
                }
                .navigationTitle(T.import.fromApp(app: importer.name))
                .navigationBarTitleDisplayMode(.inline)
                .toolbar { ToolbarItem(placement: .cancellationAction) { Button(T.common.cancel) { dismiss() }.disabled(isSigningIn) } }
            }
            .interactiveDismissDisabled()
            .onAppear {
                guard let state = app.core.logErrors({ try $0.accountImportState(importer: importer.id) }) else { return }
                showsSignIn = !state.isSignedIn && !state.canContinue
            }
            // The core only notices between two requests that nobody waits any more.
            .onDisappear {
                loading?.cancel()
                UIApplication.shared.isIdleTimerDisabled = false
            }
            .onChange(of: loading != nil) { UIApplication.shared.isIdleTimerDisabled = loading != nil }
        }
    }

    private var access: some View {
        SwiftUI.Section(T.import.getAccess) {
            ForEach(Array(importer.steps.enumerated()), id: \.offset) { index, step in
                HStack(alignment: .firstTextBaseline, spacing: Sizes.gap) {
                    Text((index + 1).formatted(.number.locale(Texts.locale))).muted().monospacedDigit()
                    Text(step)
                }
                .accessibilityElement(children: .combine)
            }
            if let link = importer.link, let url = URL(string: link.url) { Link(link.label, destination: url) }
        }
    }

    private var signIn: some View {
        SwiftUI.Section {
            ForEach(importer.fields, id: \.label) { field in
                let text = Binding { typed[field.label, default: ""] } set: { typed[field.label] = $0 }
                switch field.kind {
                case .text: TextField(field.label, text: text)
                case .secret: SecureField(field.label, text: text)
                case .username: TextField(field.label, text: text).textContentType(.username)
                case .password: SecureField(field.label, text: text).textContentType(.password)
                }
            }
            .textInputAutocapitalization(.never).autocorrectionDisabled()
            Button { submit() } label: {
                HStack {
                    Text(T.import.loadLibrary)
                    if isSigningIn { Spacer(); ProgressView() }
                }
            }
            .disabled(isSigningIn || values.contains(""))
        } footer: {
            VStack(alignment: .leading, spacing: 8) {
                if let error { Text(error.sentences).foregroundStyle(.red) }
                Text(importer.signInNote).muted()
            }
        }
    }

    private var interrupted: some View {
        SwiftUI.Section {
            Button(T.import.continueLoading) { load() }
            Button(T.import.startOver, role: .destructive) {
                do {
                    try app.core.forgetAccountImport(importer: importer.id)
                    (showsSignIn, error) = (true, nil)
                } catch { self.error = error.core }
            }
        } footer: {
            VStack(alignment: .leading, spacing: 8) {
                if let error { Text(error.sentences).foregroundStyle(.red) }
                Text(importer.loadingNote).muted()
            }
        }
    }

    private var loadingProgress: some View {
        SwiftUI.Section {
            VStack(alignment: .leading, spacing: 8) {
                ProgressView(value: Double(progress.loaded), total: Double(max(progress.total, 1)))
                Text(progress.total == 0 ? T.import.findingSeries : T.import.loadedSeries(number: progress.loaded, total: progress.total))
                    .font(.footnote).muted().monospacedDigit()
            }
            .padding(.vertical, 4)
        } footer: {
            Text(importer.loadingNote).muted()
        }
    }

    private var values: [String] { importer.fields.map { typed[$0.label, default: ""] } }

    private func submit() {
        (isSigningIn, error) = (true, nil)
        Task {
            do {
                try await app.core.signInForImport(importer: importer.id, values: values)
                for field in importer.fields where [.secret, .password].contains(field.kind) { typed[field.label] = nil }
                load()
            } catch { self.error = error.core }
            isSigningIn = false
        }
    }
    private func load() {
        let observer = LoadingObserver { progress = ($0, $1) }
        (loading, progress, error, showsSignIn) = (observer, (0, 0), nil, false)
        Task {
            do { file = try await app.core.loadAccountLibrary(importer: importer.id, progress: observer) } catch {
                self.error = error.core
                // What was loaded so far is still there, so signing in again continues it.
                if let state = try? app.core.accountImportState(importer: importer.id) { showsSignIn = !state.isSignedIn && (error.core == .LoginRequired || !state.canContinue) }
            }
            loading = nil
        }
    }
}

/// Hears how far loading is, and says whether somebody still waits for it.
private nonisolated final class LoadingObserver: ImportProgress {
    private let isStopped = OSAllocatedUnfairLock(initialState: false)
    private let report: @MainActor @Sendable (Int, Int) -> Void

    init(report: @escaping @MainActor @Sendable (Int, Int) -> Void) { self.report = report }

    func cancel() { isStopped.withLock { $0 = true } }
    func isCancelled() -> Bool { isStopped.withLock { $0 } }
    func advance(loaded: UInt32, total: UInt32) { Task { @MainActor in report(Int(loaded), Int(total)) } }
}
