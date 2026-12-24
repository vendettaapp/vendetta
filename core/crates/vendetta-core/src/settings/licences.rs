//! Whose code is in the app. `scripts/licences.ts` writes the list.

use serde::Deserialize;

#[derive(Debug, Clone, uniffi::Record)]
pub struct Licence {
    /// What is used under it.
    pub names: Vec<String>,
    /// Such as "MIT".
    pub licence: String,
    pub text: String,
}

#[derive(Default, Deserialize)]
struct Listed {
    names: Vec<String>,
    licence: String,
    text: usize,
}
#[derive(Default, Deserialize)]
struct Lists {
    texts: Vec<String>,
    ios: Vec<Listed>,
    android: Vec<Listed>,
}

#[uniffi::export]
pub fn licences() -> Vec<Licence> {
    let Lists { texts, ios, android } = serde_json::from_str(include_str!("../../licences.json")).unwrap_or_default();
    let own = if cfg!(target_os = "android") { android } else { ios };
    own.into_iter().filter_map(|l| Some(Licence { names: l.names, licence: l.licence, text: texts.get(l.text)?.clone() })).collect()
}

#[test]
fn lists_what_is_used() {
    let all = licences();
    assert!(all.iter().any(|l| l.names.iter().any(|n| n == "serde")) && all.iter().all(|l| l.text.len() > 100));
}
