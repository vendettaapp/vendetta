fn main() {
    println!("cargo::rerun-if-changed=src/texts/t.rs");
    if !std::path::Path::new("src/texts/t.rs").exists() {
        println!("cargo::error=The texts haven't been made yet. Run this once in the main folder: bun scripts/texts.ts");
    }
}
