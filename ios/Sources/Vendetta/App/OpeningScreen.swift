import SwiftUI
import VendettaCore

/// Shown while the library opens. It stays empty unless a migration runs for more than half a second.
// parity: app.updating
struct OpeningScreen: View {
    @State private var progress: Double?

    var body: some View {
        // The same background as the launch screen before it.
        Color(.systemBackground).ignoresSafeArea().overlay {
            if let progress {
                VStack(spacing: 16) {
                    Text(T.app.updatingYourLibrary).font(.headline)
                    ProgressView(value: progress)
                }
                .frame(maxWidth: 240)
            }
        }
        .task {
            try? await Task.sleep(for: .milliseconds(500))
            // The texts were loaded before the core knew the language.
            if migrationProgress() != nil { Texts.reload() }
            while !Task.isCancelled {
                if let current = migrationProgress() { progress = current }
                try? await Task.sleep(for: .milliseconds(100))
            }
        }
    }
}
