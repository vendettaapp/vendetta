//! The plugins that are part of the app, as built by `bun plugins/build.ts`. They run in the app's own runtime without a network.

use std::path::Path;

use futures::executor::block_on;

use crate::settings::colors::{contrast, mix};
use crate::settings::appearance::resolve_appearance;
use crate::trackers::manifest::{PluginKind, Theme, ThemeVariant};
use crate::*;

/// Answers every request with status 503.
struct UnavailableServer;
#[async_trait::async_trait]
impl Platform for UnavailableServer {
    async fn http(&self, _: HttpRequest) -> Result<HttpResponse> {
        Ok(HttpResponse { status: 503, headers: HashMap::new(), body: vec![] })
    }
    async fn authorize(&self, _: String, _: String) -> Result<String> {
        Err(CoreError::Cancelled)
    }
    fn secret(&self, _: String) -> Option<String> {
        None
    }
    fn set_secret(&self, _: String, _: Option<String>) -> Result<()> {
        Ok(())
    }
    fn log(&self, _: LogLevel, _: LogArea, _: String) {}
}

/// The app with its bundled plugins. `None` if the plugins weren't built.
fn open_with_bundled_plugins() -> Option<(tempfile::TempDir, Arc<Vendetta>)> {
    let bundled = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/dist");
    if !bundled.join("index.json").exists() {
        assert!(std::env::var_os("CI").is_none(), "run bun plugins/build.ts first");
        return None;
    }
    let folder = tempfile::tempdir().unwrap();
    let config = Config { data_dir: folder.path().to_string_lossy().into(), bundled_repository: Some(bundled.to_string_lossy().into()), locale: "en".into(), demo: false };
    let core = Vendetta::new(Arc::new(UnavailableServer), config, None).unwrap();
    Some((folder, core))
}

#[test]
fn all_bundled_plugins_run() {
    let Some((_folder, core)) = open_with_bundled_plugins() else { return };
    // The status passes through the plugin and back. Any other error is a bug in the plugin or the runtime.
    let check = |request: &str, result: Option<CoreError>| assert!(matches!(result, None | Some(CoreError::Http { status: 503 })), "{request}: {result:?}");
    block_on(async {
        for (kind, min_count) in [(PluginKind::Tracker, 8), (PluginKind::Comments, 5)] {
            let plugins = core.available(kind).unwrap();
            assert!(plugins.len() >= min_count, "{plugins:?}");
            for plugin in plugins {
                core.install(&plugin.id, None, Some(kind)).await.unwrap_or_else(|e| panic!("{}: {e}", plugin.id));
                core.plugin(&plugin.id).await.unwrap_or_else(|e| panic!("{}: {e}", plugin.id));
            }
        }
        for tracker in core.trackers().unwrap().into_iter().filter(|t| !t.is_built_in) {
            let id = || tracker.id.clone();
            check(&format!("search on {}", id()), core.search(id(), "a".into(), HashMap::new(), None).await.err());
            check(&format!("a series on {}", id()), core.fetch_series(id(), "12345678".into()).await.err());
            for tab in &tracker.tabs {
                let page = core.fetch_page(id(), tab.page.clone()).await;
                for section in page.iter().flat_map(|p| &p.sections).filter(|s| s.component.is_none()) {
                    let selected = section.selectors.iter().filter_map(|s| Some((s.id.clone(), s.selected.clone().or_else(|| Some(s.options.first()?.id.clone()))?))).collect();
                    check(&format!("{} of {} on {}", section.id, tab.id, id()), core.fetch_section(id(), tab.page.clone(), section.id.clone(), selected, None).await.err());
                }
                check(&format!("{} on {}", tab.id, id()), page.err());
            }
        }
    });
}

/// The contrasts of WCAG: 4.5 for text, 3 for large text and for colors that are used together with a symbol.
#[test]
fn all_themes_have_enough_contrast() {
    let Some((_folder, core)) = open_with_bundled_plugins() else { return };
    block_on(async {
        for plugin in core.available(PluginKind::Tracker).unwrap() {
            core.install(&plugin.id, None, Some(PluginKind::Tracker)).await.unwrap();
        }
    });
    let mut trackers = core.trackers().unwrap();
    assert!(trackers.len() > 8);
    // A theme without any colors uses the default ones.
    let empty_variant = |id: &str, dark| ThemeVariant { id: id.into(), name: String::new(), dark, colors: HashMap::new() };
    trackers.push(Tracker { id: "empty".into(), theme: Theme { variants: vec![empty_variant("day", false), empty_variant("night", true)], ..Theme::default() }, ..trackers[0].clone() });
    let mut failures = vec![];
    for tracker in trackers {
        for (variant, black_background) in tracker.theme.variants.iter().flat_map(|v| [(v, false), (v, true)]) {
            let appearance = resolve_appearance(&Tracker { theme_override: Some(variant.id.clone()), ..tracker.clone() }, &AppOptions { black_background, ..AppOptions::default() }, variant.dark, None);
            let color = |name: &str| appearance.colors[name].clone();
            let mut check = |foreground: &str, background: &str, ratio: f64, minimum: f64| if ratio < minimum { failures.push(format!("{} {}: {foreground} on {background} has {ratio:.2} instead of {minimum}", tracker.id, variant.id)) };
            for background in ["background", "card", "fill"] {
                for (foreground, minimum) in [("text", 4.5), ("mutedText", 4.5), ("link", 4.5)].into_iter().chain(["star", "positive", "destructive", "reading", "completed", "onHold", "dropped", "planned"].map(|name| (name, 3.0))) {
                    check(foreground, background, contrast(&color(foreground), &color(background)), minimum);
                }
            }
            check("onPrimary", "primary", contrast(&color("onPrimary"), &color("primary")), 4.5);
            // The selected one of several options, in styles that only tint its background.
            check("link", "a tint", contrast(&color("link"), &mix(&color("background"), &color("primary"), 0.1)), 4.5);
            if let Some(bar) = appearance.colors.get("bar") { check("onBar", "bar", contrast(&color("onBar"), bar), 4.5) }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
