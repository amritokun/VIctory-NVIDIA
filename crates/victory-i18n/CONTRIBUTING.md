# Translating VIctory

Create a directory in `locales` using the canonical BCP 47 language tag. Add
`locale.toml` with the language's own name and a direction of `ltr` or `rtl`.
Copy the relevant Fluent files from `en`. Keep IDs and variable names stable.
Translate complete sentences so a translator can reorder the variables or
choose a plural form. Keep commands, filenames and interface names literal.

```toml
name = "Example"
direction = "ltr"
```

Run `cargo xtask i18n generate` to regenerate the script catalog and
`cargo xtask i18n check` to check resources and display literals. The script
catalog uses text and named variables so bootstrap scripts can read it before
the Rust build exists. The Rust catalogs can use Fluent selectors and plural
forms. Rebuild VIctory to include the resource. In F1, the language appears
under the name from its metadata.

Send application-owned text through `tr!`. For diagnostics use `log!` to
let one message ID supply both the localized console and the English file
message. Pass log fields, exit codes and JSON separately. Preserve those
machine contracts when changing the text.

The check validates literal IDs passed to Rust's `tr!`, `in_locale!` and
`log!`, and labels in the F1 menu. It detects direct text in Rust CLI print
macros and the Steam launcher, PowerShell console and prompt commands,
`throw`, window `.Text` assignments and message boxes, CMD `echo`/`set /p`,
Bash `echo`/`printf`, and Python console, exit and common argparse help
calls. Script coverage includes the repository root, `scripts/` and `tools/`
outside test files. The check needs Python 3.9 or newer on PATH. It uses
Windows PowerShell on Windows, or `pwsh` where available on other systems.

The check reports file and line. It inspects direct arguments and common
format expressions. Review text assembled elsewhere, dynamic IDs, Bash
heredocs and other shell command forms when adding display code. Keep
intentional English literals as narrow file/entry-point/text exceptions in
`xtask/src/i18n_exceptions.txt`, with the reason recorded beside them.
