import SwiftUI
import VendettaCore

/// Sends the log to a computer while it is written, where `scripts/log-server.ts` shows it.
// parity: settings.log-server
struct LogServerScreen: View {
    /// From a link. It only fills in the address.
    var suggestedAddress: String?
    @State private var address = ""
    @State private var question: FormQuestion?
    @State private var status: LogServerStatus?
    @State private var error: CoreError?
    @Environment(AppModel.self) private var app
    @Environment(AppSettings.self) private var settings

    var body: some View {
        ThemedForm {
            SwiftUI.Section {
                TextField(T.log.address, text: $address, prompt: Text(verbatim: "192.168.1.10"))
                    .keyboardType(.URL).textInputAutocapitalization(.never).autocorrectionDisabled()
                    .disabled(settings.sendsLog)
                Toggle(T.log.sendToComputer, isOn: Binding(get: { settings.sendsLog }, set: { isOn in
                    if isOn { question = app.core.showErrors { try $0.logServerQuestion() } } else { set(false) }
                }))
                .disabled(address.trimmingCharacters(in: .whitespaces).isEmpty)
                if settings.sendsLog, let status {
                    Label(status.text, systemImage: status.isConnected ? "checkmark.circle" : "ellipsis.circle").foregroundStyle(.secondary)
                }
            } footer: {
                Text(T.log.logServerHelp(command: "bun scripts/log-server.ts"))
            }
        }
        .navigationTitle(T.log.sendToComputer)
        .navigationBarTitleDisplayMode(.inline)
        .alert(question?.title ?? "", isPresented: Binding(get: { question != nil }, set: { if !$0 { question = nil } }), presenting: question) { question in
            Button(question.button) { set(true) }
            Button(T.common.cancel, role: .cancel) {}
        } message: { Text($0.message) }
        .alert(for: $error)
        .onAppear { if address.isEmpty { address = settings.sendsLog ? settings.logServer : suggestedAddress ?? settings.logServer } }
        .task {
            while !Task.isCancelled {
                status = logServerStatus()
                // It turned itself off.
                if status == nil, settings.sendsLog { settings.reload() }
                try? await Task.sleep(for: .seconds(1))
            }
        }
    }

    private func set(_ isOn: Bool) {
        do { try app.core.setLogServer(address: address, isOn: isOn) } catch { self.error = error.core }
        settings.reload()
        if isOn, settings.sendsLog { address = settings.logServer }
        status = logServerStatus()
    }
}
