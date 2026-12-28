import Foundation

/// What Apple allows this copy of the app, for as long as it says so. Copies from a store have none.
public struct Profile: Sendable {
    public static let current = Profile()
    public let expiresAt: Date?
    /// AltStore, SideStore and others add the signer's team to the names of groups.
    let groups: [String]

    private init() {
        guard let url = Bundle.main.url(forResource: "embedded", withExtension: "mobileprovision"), let data = try? Data(contentsOf: url),
              // A list with a signature around it.
              let start = data.range(of: Data("<?xml".utf8)), let end = data.range(of: Data("</plist>".utf8), in: start.lowerBound..<data.endIndex),
              let list = try? PropertyListSerialization.propertyList(from: data[start.lowerBound..<end.upperBound], format: nil) as? [String: Any]
        else {
            (expiresAt, groups) = (nil, [])
            return
        }
        expiresAt = list["ExpirationDate"] as? Date
        groups = (list["Entitlements"] as? [String: Any])?["com.apple.security.application-groups"] as? [String] ?? []
    }
}
