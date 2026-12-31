import SwiftUI
import VendettaCore

/// Lets the user set the action of each tap zone.
// parity: reader.own-zones
struct TapZonesScreen: View {
    let isStrip: Bool
    @State private var grid: TapZoneGrid?
    @State private var error: CoreError?
    @State private var isResetting = false
    @Environment(AppModel.self) private var app
    private static let height: CGFloat = 440

    var body: some View {
        ThemedForm {
            SwiftUI.Section {
                if let grid { zonesOverScreen(grid).frame(maxWidth: .infinity).padding(.vertical, 8) }
            } footer: { Text(T.settings.eachPartOfTheScreen) }
            SwiftUI.Section {
                Button(T.settings.resetZones, role: .destructive) { isResetting = true }
                    .confirmationDialog(T.settings.resetZones, isPresented: $isResetting, titleVisibility: .visible) { Button(T.common.reset, role: .destructive) { set(nil) } }
            }
        }
        .navigationTitle(T.settings.ownZones)
        .navigationBarTitleDisplayMode(.inline)
        .alert(for: $error)
        .onAppear(perform: load)
    }

    private func zonesOverScreen(_ grid: TapZoneGrid) -> some View {
        let sizes = [grid.edgeSize, 1 - 2 * grid.edgeSize, grid.edgeSize]
        let width = Self.height * 0.6
        return IllustrationView(picture: grid.illustration, height: Self.height).overlay {
            VStack(spacing: 0) {
                ForEach(0..<3) { row in
                    HStack(spacing: 0) {
                        ForEach(0..<3) { column in zone(row * 3 + column, grid).frame(width: width * sizes[column], height: Self.height * sizes[row]) }
                    }
                }
            }
        }
    }
    private func zone(_ index: Int, _ grid: TapZoneGrid) -> some View {
        Menu {
            Picker(T.settings.ownZones, selection: Binding(get: { grid.zones[index] }, set: { action in
                var zones = grid.zones
                zones[index] = action
                set(zones)
            })) { ForEach(grid.choices, id: \.self) { Text($0.label()).tag($0) } }
        } label: {
            Text(grid.zones[index].label()).font(.caption.weight(.medium)).multilineTextAlignment(.center).minimumScaleFactor(0.7)
                .padding(4).frame(maxWidth: .infinity, maxHeight: .infinity).contentShape(.rect)
                .border(.primary.opacity(0.12), width: 0.5)
        }
        .foregroundStyle(.primary)
    }

    private func load() { grid = app.core.logErrors { try $0.tapZoneGrid(isLongStrip: isStrip) } }
    private func set(_ zones: [InputAction]?) {
        do { try app.core.setTapZoneGrid(isLongStrip: isStrip, zones: zones) } catch { self.error = error.core }
        load()
        ReaderSettings.shared.reload()
    }
}
