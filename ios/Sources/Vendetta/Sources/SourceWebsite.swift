import SwiftUI
import VendettaCore
import WebKit

/// The website of a source, inside the app. Who signs in there does so for the source as well.
// parity: sources.website
struct SourceWebsite: View {
    let url: URL
    @State private var webView = SiteCheckPage.makeWebView()
    @Environment(\.dismiss) private var dismiss

    static func open(_ url: URL) {
        guard ["http", "https"].contains(url.scheme?.lowercased()) else { return }
        UIApplication.shared.topScreen?.present(UIHostingController(rootView: SourceWebsite(url: url)), animated: true)
    }

    var body: some View {
        NavigationStack {
            VStack(spacing: 0) {
                Text(T.siteCheck.readWithYourAccount)
                    .font(.footnote)
                    .foregroundStyle(.secondary)
                    .multilineTextAlignment(.center)
                    .padding(.horizontal, 24)
                    .padding(.bottom, 12)
                WebPage(view: webView).ignoresSafeArea(edges: .bottom)
            }
            .navigationTitle(url.host() ?? "")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button(T.common.done) { dismiss() } }
                ToolbarItem(placement: .primaryAction) {
                    Menu {
                        Button(T.siteCheck.reload, systemImage: "arrow.clockwise") { webView.reload() }
                        RemoveButton(T.siteCheck.forgetWebsite) {
                            Task {
                                await WebsiteCookies.delete(url)
                                webView.load(URLRequest(url: url))
                            }
                        }
                    } label: { Image(systemName: "ellipsis.circle").accessibilityLabel(T.common.more) }
                }
            }
        }
        .onAppear {
            guard webView.url == nil else { return }
            webView.allowsBackForwardNavigationGestures = true
            webView.load(URLRequest(url: url))
        }
        .onDisappear { Task { await WebsiteCookies.sendToExtensions() } }
    }
}

/// WebKit keeps the cookies of websites, and what runs the sources only has them while the app runs.
enum WebsiteCookies {
    private static var store: WKWebsiteDataStore { .default() }

    /// Gives the sources what WebKit has.
    static func sendToExtensions() async { await notifyExtensions(await store.httpCookieStore.allCookies()) }

    static func delete(_ url: URL) async {
        guard let host = url.host()?.lowercased() else { return }
        let cookies = await store.httpCookieStore.allCookies().filter { Clearance.domain(Clearance.cookieDomain($0), covers: host) || Clearance.domain(host, covers: Clearance.cookieDomain($0)) }
        for cookie in cookies { await store.httpCookieStore.deleteCookie(cookie) }
        await notifyExtensions(cookies, areDeleted: true)
    }
    static func deleteAll() async {
        let cookies = await store.httpCookieStore.allCookies()
        await store.removeData(ofTypes: WKWebsiteDataStore.allWebsiteDataTypes(), modifiedSince: .distantPast)
        await notifyExtensions(cookies, areDeleted: true)
    }

    private static func notifyExtensions(_ cookies: [HTTPCookie], areDeleted: Bool = false) async {
        #if canImport(JavaBridge)
        // A clearance only works with its user agent. `Clearance` handles those cookies.
        let plain = cookies.filter { !Clearance.cookieNames.contains($0.name) }.map { $0.plain(until: areDeleted ? .init(timeIntervalSince1970: 0) : $0.expiresDate) }
        guard !plain.isEmpty, let message = try? JSONSerialization.data(withJSONObject: ["do": "cookies", "cookies": plain]) else { return }
        _ = await ExtensionHost.sendEvent(String(decoding: message, as: UTF8.self))
        #endif
    }
}

nonisolated extension HTTPCookie {
    /// For Java.
    func plain(until date: Date?) -> [String: Any] {
        var plain: [String: Any] = ["name": name, "value": value, "domain": domain.lowercased(), "path": path, "secure": isSecure]
        if let date { plain["expires"] = Int(date.timeIntervalSince1970 * 1000) }
        return plain
    }
}
