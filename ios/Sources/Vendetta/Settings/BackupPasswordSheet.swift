import SwiftUI
import VendettaCore

/// Asks for the password of a backup, or for a new one that is typed twice.
// parity: backup.password
struct BackupPasswordSheet: View {
    enum Purpose {
        case open
        /// `remove` is there if a password is set.
        case set(remove: (() throws -> Void)?)
    }
    let purpose: Purpose
    /// Returns whether the password is right. The sheet stays open until it is.
    let submit: (String) async throws -> Bool
    @State private var password = ""
    @State private var repeated = ""
    @State private var isWrong = false
    @State private var isBusy = false
    @State private var confirmsRemoval = false
    @State private var error: CoreError?
    @FocusState private var focus: Field?
    @Environment(\.dismiss) private var dismiss

    private enum Field { case password, repeated }
    private var isNew: Bool { if case .set = purpose { true } else { false } }
    private var isDifferent: Bool { isNew && !repeated.isEmpty && !password.hasPrefix(repeated) }
    private var isReady: Bool { !password.isEmpty && (!isNew || password == repeated) }
    private var footer: String {
        if isDifferent { T.backup.passwordsDiffer } else if isNew { T.backup.passwordExplained } else if isWrong { T.backup.wrongPassword } else { T.backup.passwordNeeded }
    }

    var body: some View {
        NavigationStack {
            ThemedForm {
                SwiftUI.Section {
                    SecureField(T.library.password, text: $password).focused($focus, equals: .password)
                        .submitLabel(isNew ? .next : .go).onSubmit { if isNew { focus = .repeated } else { send() } }
                    if isNew {
                        SecureField(T.backup.repeatPassword, text: $repeated).focused($focus, equals: .repeated).submitLabel(.done).onSubmit { send() }
                    }
                } footer: { Text(footer).muted() }
                .textInputAutocapitalization(.never).autocorrectionDisabled()
                if case .set(let remove?) = purpose {
                    SwiftUI.Section {
                        Button(T.backup.removePassword, role: .destructive) { confirmsRemoval = true }
                            .confirmationDialog(T.backup.removePasswordQuestion, isPresented: $confirmsRemoval, titleVisibility: .visible) {
                                Button(T.backup.removePassword, role: .destructive) {
                                    do {
                                        try remove()
                                        dismiss()
                                    } catch { self.error = error.core }
                                }
                            } message: { Text(T.backup.removePasswordText) }
                    }
                }
            }
            .navigationTitle(T.backup.backupPassword)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button(T.common.cancel) { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    if isBusy { ProgressView() } else { Button(isNew ? T.common.save : T.series.open) { send() }.disabled(!isReady) }
                }
            }
            .alert(for: $error)
        }
        .interactiveDismissDisabled(isBusy)
        .onAppear { focus = .password }
    }

    private func send() {
        guard isReady, !isBusy else { return }
        isBusy = true
        Task {
            do {
                if try await submit(password) {
                    dismiss()
                } else {
                    isWrong = true
                    password = ""
                    focus = .password
                }
            } catch { self.error = error.core }
            isBusy = false
        }
    }
}
