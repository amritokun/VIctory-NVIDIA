use std::{fs, path::Path, process::Command};

use anyhow::{Context, Result, bail, ensure};
use proc_macro2::{Delimiter, TokenStream, TokenTree};
use victory_i18n::tr;

use super::MessageIndex;

pub(super) fn check(root: &Path, english: &MessageIndex, display: bool) -> Result<()> {
    let mut issues = Vec::new();
    check_rust(root, english, display, &mut issues)?;
    if display {
        check_scripts(root, &mut issues)?;
    }
    if !issues.is_empty() {
        bail!("{}\n{}", tr!("xtask-i18n-check-failed"), issues.join("\n"));
    }
    Ok(())
}

fn check_rust(root: &Path, english: &MessageIndex, display: bool, issues: &mut Vec<String>) -> Result<()> {
    for directory in ["apps", "crates", "scripts", "xtask/src"] {
        for entry in walkdir::WalkDir::new(root.join(directory)) {
            let entry = entry?;
            let file = entry.path();
            if file.extension().is_none_or(|ext| ext != "rs") {
                continue;
            }
            let path = file.strip_prefix(root)?.to_string_lossy().replace('\\', "/");
            let source = fs::read_to_string(file)
                .with_context(|| tr!("xtask-i18n-read", "path" => path.as_str()))?;
            let tokens = source.parse::<TokenStream>().map_err(|e| {
                anyhow::anyhow!(tr!("xtask-i18n-rust-parse", "path" => path.as_str(), "error" => e.to_string()))
            })?;
            let cli = display && ((path.starts_with("apps/") && path.contains("/src/"))
                || path == "scripts/play-steam.rs");
            rust_tokens(tokens, &path, cli, english, issues);
        }
    }
    Ok(())
}

fn rust_tokens(tokens: TokenStream, path: &str, cli: bool, english: &MessageIndex, issues: &mut Vec<String>) {
    let mut tokens = tokens.into_iter().peekable();
    while let Some(token) = tokens.next() {
        match token {
            TokenTree::Group(group) => rust_tokens(group.stream(), path, cli, english, issues),
            TokenTree::Ident(name) if name == "label"
                && path == "crates/victory-gpu/src/host/menu.rs"
                && matches!(tokens.peek(), Some(TokenTree::Punct(p)) if p.as_char() == ':') =>
            {
                tokens.next();
                if let Some(token) = tokens.peek() {
                    check_message(token, path, english, issues);
                }
            }
            TokenTree::Ident(name) if matches!(tokens.peek(), Some(TokenTree::Punct(p)) if p.as_char() == '!') => {
                tokens.next();
                let Some(TokenTree::Group(group)) = tokens.next() else { continue };
                let name = name.to_string();
                let tokens_in_macro: Vec<_> = group.stream().into_iter().collect();
                let mut args = tokens_in_macro.split(comma);
                let literal_id = match name.as_str() {
                    "tr" => args.next(),
                    "in_locale" => args.nth(1),
                    "log" => match args.next() {
                        Some([TokenTree::Ident(name), ..]) if name == "target" => args.nth(1),
                        _ => args.next(),
                    },
                    _ => None,
                };
                if let Some([token]) = literal_id {
                    check_message(token, path, english, issues);
                }
                if cli && matches!(name.as_str(), "print" | "println" | "eprint" | "eprintln") {
                    rust_output_literals(&tokens_in_macro, &mut |token| {
                        if let Some(text) = rust_string(token)
                            && rust_text(&text)
                        {
                            report(issues, path, token.span().start().line, &name, &text);
                        }
                    });
                }
                rust_tokens(group.stream(), path, cli, english, issues);
            }
            _ => {}
        }
    }
}

fn comma(token: &TokenTree) -> bool {
    matches!(token, TokenTree::Punct(p) if p.as_char() == ',')
}

fn rust_output_literals(tokens: &[TokenTree], report: &mut impl FnMut(&TokenTree)) {
    for arg in tokens.split(comma) {
        // A named formatting argument is itself a display value.
        let arg = match arg {
            [TokenTree::Ident(_), TokenTree::Punct(eq), value @ ..] if eq.as_char() == '=' => value,
            _ => arg,
        };
        let group = match arg {
            [token @ TokenTree::Literal(_)] => {
                report(token);
                continue;
            }
            [token @ TokenTree::Literal(_), TokenTree::Punct(dot), TokenTree::Ident(method), TokenTree::Group(_)]
                if dot.as_char() == '.' && (method == "to_owned" || method == "to_string") =>
            {
                report(token);
                continue;
            }
            [TokenTree::Group(group)] if group.delimiter() == Delimiter::Parenthesis => group,
            [.., TokenTree::Ident(name), TokenTree::Punct(bang), TokenTree::Group(group)]
                if bang.as_char() == '!' && matches!(name.to_string().as_str(), "format" | "format_args" | "concat") =>
            {
                group
            }
            _ => continue,
        };
        rust_output_literals(&group.stream().into_iter().collect::<Vec<_>>(), report);
    }
}

fn check_message(token: &TokenTree, path: &str, english: &MessageIndex, issues: &mut Vec<String>) {
    if let Some(id) = rust_string(token)
        && !english.contains_key(&id)
    {
        issues.push(format!("{path}:{}: {}", token.span().start().line,
            tr!("xtask-i18n-unregistered", "id" => id)));
    }
}

fn rust_string(token: &TokenTree) -> Option<String> {
    let TokenTree::Literal(literal) = token else { return None };
    let source = literal.to_string();
    let quoted = source.strip_prefix('r').map_or(source.as_str(), |raw| raw.trim_start_matches('#'));
    let (text, _) = quoted.strip_prefix('"')?.rsplit_once('"')?;
    Some(text.to_owned())
}

fn rust_text(text: &str) -> bool {
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '{' if chars.peek() == Some(&'{') => { chars.next(); }
            '{' => { chars.by_ref().find(|ch| *ch == '}'); }
            '\\' => { chars.next(); }
            letter if letter.is_alphabetic() => return true,
            _ => {}
        }
    }
    false
}

fn check_scripts(root: &Path, issues: &mut Vec<String>) -> Result<()> {
    let python = if cfg!(windows) { "python" } else { "python3" };
    check_script(root, python, &["-I", "xtask/src/i18n_scripts.py"], issues)?;
    let powershell = if cfg!(windows) { "powershell.exe" } else { "pwsh" };
    let mut args = vec!["-NoProfile", "-NonInteractive"];
    if cfg!(windows) {
        args.extend(["-ExecutionPolicy", "Bypass"]);
    }
    args.extend(["-File", "xtask/src/i18n_scripts.ps1"]);
    check_script(root, powershell, &args, issues)
}

fn check_script(root: &Path, program: &str, args: &[&str], issues: &mut Vec<String>) -> Result<()> {
    let result = Command::new(program).args(args).current_dir(root).output();
    if program == "pwsh" && result.as_ref().is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) {
        eprintln!("{}", tr!("xtask-i18n-powershell-skipped"));
        return Ok(());
    }
    let output = result
        .with_context(|| tr!("xtask-i18n-script-start", "program" => program))?;
    ensure!(output.status.success(),
        "{}", tr!("xtask-i18n-script-failed", "program" => program,
            "error" => String::from_utf8_lossy(&output.stderr)));
    let findings: Vec<(String, usize, String, String)> = serde_json::from_slice(&output.stdout)
        .with_context(|| tr!("xtask-i18n-script-result", "program" => program))?;
    for (path, line, sink, text) in findings {
        report(issues, &path, line, &sink, &text);
    }
    Ok(())
}

fn report(issues: &mut Vec<String>, path: &str, line: usize, sink: &str, text: &str) {
    let key = format!("{path}\t{sink}\t{}", serde_json::json!(text));
    if !include_str!("i18n_exceptions.txt").lines().any(|exception| exception == key) {
        issues.push(format!("{path}:{line}: {}",
            tr!("xtask-i18n-untranslated", "sink" => sink, "text" => format!("{text:?}"))));
    }
}
