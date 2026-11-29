use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail, ensure};
use fluent_syntax::ast::{Entry, Expression, InlineExpression, Pattern, PatternElement};

type Parameters = BTreeSet<String>;
type MessageIndex = BTreeMap<String, Parameters>;
type ScriptMessages = BTreeMap<String, String>;

pub fn run(root: &Path, generate: bool) -> Result<()> {
    let mut languages = BTreeMap::new();
    let mut scripts = BTreeMap::new();
    for locale in victory_i18n::available() {
        let directory = root.join("crates/victory-i18n/locales").join(locale.tag());
        let (messages, script_messages) = read(&directory)?;
        languages.insert(locale.tag(), messages);
        scripts.insert(locale.tag(), script_messages);
    }
    let english = &languages["en"];
    for (tag, messages) in &languages {
        for (id, args) in messages {
            ensure!(english.get(id) == Some(args), "{tag}/{id}: unknown message or different arguments");
        }
        if *tag == "zh-CN" {
            let missing: Vec<_> = english.keys().filter(|id| !messages.contains_key(*id)).collect();
            ensure!(missing.is_empty(), "{tag}: missing messages: {missing:?}");
        }
    }
    check_rust_messages(root, english)?;

    let output = root.join("scripts/i18n/messages.json");
    let json = serde_json::to_string_pretty(&scripts)? + "\n";
    if generate {
        fs::create_dir_all(output.parent().expect("script catalog directory"))?;
        fs::write(&output, json)?;
    } else {
        ensure!(
            fs::read_to_string(&output).ok().is_some_and(|content| content.replace("\r\n", "\n") == json),
            "script catalog is stale; run cargo xtask i18n generate"
        );
    }
    println!("{}", victory_i18n::tr!("i18n-checked", "locales" => languages.len(), "messages" => english.len()));
    Ok(())
}

fn check_rust_messages(root: &Path, english: &MessageIndex) -> Result<()> {
    for directory in ["apps", "crates", "xtask/src"] {
        for item in walkdir::WalkDir::new(root.join(directory)) {
            let item = item?;
            let file = item.path();
            if file.extension().is_none_or(|extension| extension != "rs") {
                continue;
            }
            let text = fs::read_to_string(file)?;
            for (start, _) in text.match_indices("tr!(") {
                if start > 0 && (text.as_bytes()[start - 1].is_ascii_alphanumeric() || text.as_bytes()[start - 1] == b'_') {
                    continue;
                }
                let Some(rest) = text[start..].strip_prefix("tr!(\"") else { continue };
                let Some((id, _)) = rest.split_once('"') else { continue };
                if !id.bytes().all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == b'-') {
                    continue;
                }
                ensure!(english.contains_key(id), "{}: unregistered message {id}", file.display());
            }
        }
    }
    Ok(())
}

fn read(directory: &Path) -> Result<(MessageIndex, ScriptMessages)> {
    let mut messages = BTreeMap::new();
    let mut scripts = BTreeMap::new();
    for file in fs::read_dir(directory)? {
        let file = file?.path();
        if file.extension().is_none_or(|ext| ext != "ftl") {
            continue;
        }
        let text = fs::read_to_string(&file).with_context(|| file.display().to_string())?;
        let resource = fluent_syntax::parser::parse(text.as_str())
            .map_err(|(_, errors)| anyhow::anyhow!("{}: {errors:?}", file.display()))?;
        let for_script = file.file_name().is_some_and(|name| name == "scripts.ftl");
        for entry in resource.body {
            let Entry::Message(message) = entry else { continue };
            let id = message.id.name;
            let mut args = Parameters::new();
            if let Some(pattern) = &message.value {
                pattern_parameters(pattern, &mut args);
            }
            for attribute in &message.attributes {
                pattern_parameters(&attribute.value, &mut args);
            }
            ensure!(messages.insert(id.to_owned(), args).is_none(), "{}: duplicate {id}", file.display());
            if for_script {
                let pattern = message.value.with_context(|| format!("script message {id} has no value"))?;
                let mut text = String::new();
                for element in pattern.elements {
                    match element {
                        PatternElement::TextElement { value } => text.push_str(value),
                        PatternElement::Placeable { expression: Expression::Inline(InlineExpression::VariableReference { id }) } => {
                            text.push('{');
                            text.push_str(id.name);
                            text.push('}');
                        }
                        _ => bail!("script message {id} must use text and named arguments only"),
                    }
                }
                scripts.insert(id.to_owned(), text);
            }
        }
    }
    Ok((messages, scripts))
}

fn pattern_parameters(pattern: &Pattern<&str>, args: &mut Parameters) {
    for element in &pattern.elements {
        if let PatternElement::Placeable { expression } = element {
            expression_parameters(expression, args);
        }
    }
}

fn expression_parameters(expression: &Expression<&str>, args: &mut Parameters) {
    match expression {
        Expression::Inline(inline) => inline_parameters(inline, args),
        Expression::Select { selector, variants } => {
            inline_parameters(selector, args);
            for variant in variants {
                pattern_parameters(&variant.value, args);
            }
        }
    }
}

fn inline_parameters(expression: &InlineExpression<&str>, args: &mut Parameters) {
    match expression {
        InlineExpression::VariableReference { id } => { args.insert(id.name.to_owned()); }
        InlineExpression::Placeable { expression } => expression_parameters(expression, args),
        InlineExpression::FunctionReference { arguments, .. }
        | InlineExpression::TermReference { arguments: Some(arguments), .. } => {
            for item in &arguments.positional {
                inline_parameters(item, args);
            }
            for item in &arguments.named {
                inline_parameters(&item.value, args);
            }
        }
        _ => {}
    }
}
