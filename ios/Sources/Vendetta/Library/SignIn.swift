import SwiftUI
import VendettaCore

// parity: trackers.sign-in
struct SignInButton<Title: View>: View {
    let tracker: Tracker
    /// In a list, where it waits at the end of the row like the others.
    var isRow = false
    @ViewBuilder let title: Title
    @State private var isBusy = false
    @State private var showsForm = false
    @State private var error: CoreError?
    @Environment(AppModel.self) private var app

    var body: some View {
        Button {
            guard tracker.signIn == .browser else { showsForm = true; return }
            isBusy = true
            Task {
                do { try await app.signIn(tracker) } catch {
                    if error.core != .Cancelled { self.error = error.core }
                }
                isBusy = false
            }
        } label: {
            if isRow {
                HStack { title; if isBusy { Spacer(); ProgressView() } }
            } else {
                title.opacity(isBusy ? 0 : 1).overlay { if isBusy { ProgressView() } }
            }
        }
        .disabled(isBusy)
        .alert(for: $error)
        .reportsOpenSheet(while: showsForm)
        .sheet(isPresented: $showsForm) { SignInSheet(tracker: tracker) }
    }
}

/// For trackers without a sign-in page of their own.
// parity: trackers.sign-in-here
private struct SignInSheet: View {
    let tracker: Tracker
    @State private var name = ""
    @State private var secret = ""
    @State private var isBusy = false
    @State private var error: CoreError?
    @FocusState private var focus: Field?
    @Environment(AppModel.self) private var app
    @Environment(\.dismiss) private var dismiss
    @Environment(\.openURL) private var openURL

    private enum Field { case name, secret }
    private var isToken: Bool { if case .token = tracker.signIn { true } else { false } }
    private var page: URL? {
        switch tracker.signIn {
        case .browser: nil
        case .password(let url), .token(let url): url.flatMap(URL.init(string:))
        }
    }

    var body: some View {
        NavigationStack {
            ThemedForm {
                SwiftUI.Section {
                    if !isToken {
                        TextField(T.library.usernameOrEmail, text: $name).textContentType(.username).focused($focus, equals: .name)
                            .submitLabel(.next).onSubmit { focus = .secret }
                    }
                    SecureField(isToken ? T.library.token : T.library.password, text: $secret).textContentType(isToken ? nil : .password).focused($focus, equals: .secret)
                        .submitLabel(.go).onSubmit { submit() }
                } footer: {
                    Text(isToken ? T.signIn.tokenExplained(tracker: tracker.name) : T.signIn.passwordExplained(tracker: tracker.name)).muted()
                }
                .textInputAutocapitalization(.never).autocorrectionDisabled()
                if let page { SwiftUI.Section { Button(isToken ? T.library.getAToken : T.library.createAnAccount) { openURL(page) } } }
            }
            .navigationTitle(T.signIn.title(tracker: tracker.name))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button(T.common.cancel) { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    if isBusy { ProgressView() } else { Button(T.library.signIn) { submit() }.disabled(!isReady) }
                }
            }
            .alert(for: $error)
        }
        .opaqueSheet()
        .interactiveDismissDisabled(isBusy)
        .onAppear { focus = isToken ? .secret : .name }
    }

    private var isReady: Bool { !secret.isEmpty && (isToken || !name.isEmpty) }
    private func submit() {
        guard isReady, !isBusy else { return }
        isBusy = true
        Task {
            do {
                try await app.signIn(tracker, name: name, secret: secret)
                dismiss()
            } catch { self.error = error.core }
            isBusy = false
        }
    }
}

struct AccountSection: View {
    let tracker: Tracker
    @State private var confirming = false
    @State private var error: CoreError?
    @Environment(AppModel.self) private var app

    var body: some View {
        SwiftUI.Section(T.library.account) {
            if let account = tracker.account {
                HStack(spacing: 12) {
                    RemoteImage(account.avatar, size: 40, icon: "person.fill").frame(width: 40, height: 40).clipShape(.circle)
                    Text(account.name).font(.headline)
                }
                Button(T.library.signOut, role: .destructive) { confirming = true }
                    .confirmationDialog(T.signIn.outQuestion(tracker: tracker.name), isPresented: $confirming, titleVisibility: .visible) {
                        Button(T.library.signOut, role: .destructive) {
                            Task { do { try await app.signOut(tracker) } catch { self.error = error.core } }
                        }
                    } message: {
                        let waiting = Int(app.core.logErrors { try $0.pendingChangeCount(tracker: tracker.id) } ?? 0)
                        Text(waiting == 0 ? T.signIn.libraryStays(tracker: tracker.name) : T.signIn.changesLost(waiting, tracker: tracker.name))
                    }
            } else {
                SignInButton(tracker: tracker, isRow: true) { Text(T.signIn.title(tracker: tracker.name)) }
            }
        }
        .alert(for: $error)
    }
}
