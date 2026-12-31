import SwiftUI
import VendettaCore

/// Shown while the library opens. It stays empty at first, so that a normal start doesn't flash: a migration shows after half a second, and
/// anything else that takes long after two, such as a library that something else is using.
// parity: app.updating
struct OpeningScreen: View {
    @State private var progress: Double?
    @State private var takesLong = false

    private var title: String? {
        if progress != nil { T.app.updatingYourLibrary } else if takesLong { T.app.openingLibrary } else { nil }
    }

    var body: some View {
        // The same background as the launch screen before it.
        Color(.systemBackground).ignoresSafeArea().overlay {
            if let title {
                VStack(spacing: 16) {
                    Text(title).font(.headline).multilineTextAlignment(.center)
                    if let progress { ProgressView(value: progress) } else { ProgressView() }
                }
                .frame(maxWidth: 240)
                .accessibilityElement(children: .combine)
            }
        }
        .onChange(of: title) { if let title { UIAccessibility.post(notification: .announcement, argument: title) } }
        .task {
            let start = ContinuousClock.now
            try? await Task.sleep(for: .milliseconds(500))
            // Ends with this screen, as soon as the library is open or can't be opened.
            while !Task.isCancelled {
                let current = migrationProgress()
                let isLate = start.duration(to: .now) >= .seconds(2)
                // The texts were loaded before the core knew the language.
                if current != nil || isLate { Texts.reload() }
                if let current { progress = current }
                if isLate, !takesLong { takesLong = true }
                try? await Task.sleep(for: .milliseconds(100))
            }
        }
    }
}
