use std::collections::BTreeSet;
use std::env;
use std::fmt::Write;
use std::fs;
use std::path::PathBuf;

fn main() {
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("manifest directory")).join("locales");
    println!("cargo:rerun-if-changed={}", root.display());
    let mut dirs: Vec<_> = fs::read_dir(&root).expect("language catalogs").map(|entry| entry.unwrap().path())
        .filter(|path| path.is_dir()).collect();
    dirs.sort();

    let mut locales = String::from("const LOCALES: &[Locale] = &[\n");
    let mut resources = String::from("const RESOURCES: &[&[&str]] = &[\n");
    for (index, dir) in dirs.iter().enumerate() {
        let tag = dir.file_name().and_then(|name| name.to_str()).expect("UTF-8 language tag");
        let parsed: unic_langid::LanguageIdentifier = tag.parse().unwrap_or_else(|e| panic!("invalid locale {tag}: {e}"));
        assert_eq!(parsed.to_string(), tag, "use canonical BCP 47 casing");
        let manifest = dir.join("locale.toml");
        let contents = fs::read_to_string(&manifest).unwrap_or_else(|e| panic!("{}: {e}", manifest.display()));
        let metadata: toml::Table = contents.parse().unwrap_or_else(|e| panic!("{}: {e}", manifest.display()));
        let name = metadata.get("name").and_then(toml::Value::as_str).expect("locale name");
        let rtl = match metadata.get("direction").and_then(toml::Value::as_str) {
            Some("ltr") => false,
            Some("rtl") => true,
            _ => panic!("{tag}: direction must be ltr or rtl"),
        };
        writeln!(locales, "    Locale {{ index: {index}, tag: {tag:?}, name: {name:?}, rtl: {rtl} }},").unwrap();
        resources.push_str("    &[\n");
        let mut files: Vec<_> = fs::read_dir(dir).unwrap().map(|entry| entry.unwrap().path())
            .filter(|file| file.extension().is_some_and(|ext| ext == "ftl")).collect();
        files.sort();
        assert!(!files.is_empty(), "{tag} has no Fluent resources");
        let mut messages = BTreeSet::new();
        for file in files {
            let text = fs::read_to_string(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
            let resource = fluent_syntax::parser::parse(text.as_str())
                .unwrap_or_else(|(_, errors)| panic!("{}: {errors:?}", file.display()));
            for entry in resource.body {
                if let fluent_syntax::ast::Entry::Message(message) = entry {
                    assert!(messages.insert(message.id.name.to_owned()),
                        "{}: duplicate message {}", file.display(), message.id.name);
                }
            }
            writeln!(resources, "        include_str!({:?}),", file.as_os_str()).unwrap();
        }
        resources.push_str("    ],\n");
    }
    for tag in ["en", "zh-CN"] {
        assert!(dirs.iter().any(|path| path.ends_with(tag)), "required catalog: {tag}");
    }
    locales.push_str("];\n");
    resources.push_str("];\n");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("catalog.rs");
    fs::write(out, locales + &resources).expect("write embedded catalog registry");
}
