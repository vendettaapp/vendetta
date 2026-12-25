import SwiftUI
import VendettaCore

/// Series that were hidden, to bring them back.
struct HiddenSeriesScreen: View {
    let tracker: Tracker
    @State private var hidden: [SeriesItem] = []
    @Environment(AppModel.self) private var app

    var body: some View {
        ThemedList {
            SwiftUI.Section {
                ForEach(hidden, id: \.id) { item in
                    HStack(spacing: Sizes.gap) {
                        Button { app.show(item.id, of: tracker.id) } label: {
                            HStack(spacing: Sizes.gap) {
                                Cover(url: item.cover, width: Sizes.cover, isMature: item.mature)
                                Text(item.title).font(.subheadline.weight(.semibold)).lineLimit(2)
                                Spacer(minLength: 0)
                            }
                            .contentShape(.rect)
                        }
                        .buttonStyle(.plain)
                        Button(T.categories.showAgain) {
                            app.showAgain(item)
                            withAnimation { hidden.removeAll { $0.id == item.id } }
                        }
                        .buttonStyle(.bordered).buttonBorderShape(.capsule).controlSize(.small)
                    }
                }
            } footer: {
                if !hidden.isEmpty { Text(T.categories.theyDontComeUpIn) }
            }
        }
        .overlay { if hidden.isEmpty { ContentUnavailableView(T.categories.noHiddenSeries, systemImage: "nosign") } }
        .navigationTitle(T.categories.hiddenSeries)
        .navigationBarTitleDisplayMode(.inline)
        .onAppear { hidden = (try? app.core.unwantedSeries(tracker: tracker.id)) ?? [] }
    }
}
