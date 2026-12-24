import SwiftUI
import VendettaCore

struct FactList: View {
    let rows: [MetadataRow]
    @Environment(\.palette) private var palette
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            ForEach(Array(rows.enumerated()), id: \.offset) { index, row in
                if index > 0, !palette.style.isStriped { Divider().overlay(palette.border) }
                let isInline = palette.style.hasInlineFacts && !typeSize.isAccessibilitySize
                let layout = isInline ? AnyLayout(HStackLayout(alignment: .top, spacing: 12)) : AnyLayout(VStackLayout(alignment: .leading, spacing: 6))
                layout {
                    Text(row.label).font(isInline ? .subheadline : .caption).foregroundStyle(palette.muted).frame(width: isInline ? 116 : nil, alignment: .leading)
                        // Level with the first line of chips.
                        .padding(.top, isInline && row.value == nil ? 8 : 0)
                    if let value = row.value {
                        Text(value).font(.subheadline).foregroundStyle(palette.text).textSelection(.enabled)
                    }
                    if !row.chips.isEmpty {
                        let isShort = row.chips.count > 1 && row.chips.allSatisfy { $0.image != nil }
                        FlowLayout(spacing: 6) {
                            ForEach(Array(row.chips.enumerated()), id: \.offset) { _, chip in ChipView(chip: chip, isShort: isShort) }
                        }
                    }
                }
                .padding(.vertical, 10)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, palette.style.isStriped ? Sizes.margin : 14)
                .striped(index, palette)
            }
        }
        .panel(palette)
        .padding(.horizontal, palette.style.isStriped ? 0 : Sizes.margin)
    }
}
