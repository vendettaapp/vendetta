import SwiftUI
import VendettaCore

// parity: sources.server
struct ConnectServer: View {
    @Environment(AppModel.self) private var app
    @State private var address = ""
    @State private var user = ""
    @State private var password = ""
    @State private var isBusy = false
    @State private var error: CoreError?

    var body: some View {
        SwiftUI.Section {
            TextField(T.sources.address, text: $address, prompt: Text("192.168.1.10:4567"))
                .keyboardType(.URL).textInputAutocapitalization(.never).autocorrectionDisabled()
            TextField(T.sources.userName, text: $user, prompt: Text(T.sources.userNameIfItHas))
                .textContentType(.username).textInputAutocapitalization(.never).autocorrectionDisabled()
            if !user.isEmpty { SecureField(T.sources.password, text: $password).textContentType(.password) }
            Button {
                error = nil
                isBusy = true
                Task {
                    do { try await app.connectSources(address: address, user: user, password: password) } catch { self.error = error.core }
                    isBusy = false
                }
            } label: {
                HStack {
                    Text(isBusy ? T.sources.connecting : T.sources.connect)
                    if isBusy { Spacer(); ProgressView() }
                }
            }
            .disabled(address.isEmpty || isBusy)
        } header: {
            Text(T.sources.suwayomiServer2)
        } footer: {
            VStack(alignment: .leading, spacing: 8) {
                if let error { Text("\(error.title)\n\(error.detail)").foregroundStyle(.red) }
                Text(T.sources.suwayomiIsAFreeProgram)
                Link(T.sources.getSuwayomi, destination: URL(string: "https://github.com/Suwayomi/Suwayomi-Server")!)
            }
        }
    }
}
