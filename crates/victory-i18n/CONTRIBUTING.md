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
`cargo xtask i18n check` to check message IDs and parameters. The script
catalog uses text and named variables so bootstrap scripts can read it before
the Rust build exists. The Rust catalogs can use Fluent selectors and plural
forms. Rebuild VIctory to include the resource. In F1, the language appears
under the name from its metadata.

Send application-owned text through `tr!`. For diagnostics use `log!` to
let one message ID supply both the localized console and the English file
message. Pass log fields, exit codes and JSON separately. Preserve those
machine contracts when changing the text.
