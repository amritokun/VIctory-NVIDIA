# Changelog

## [Não publicado / Unreleased] — fork experimental

### Adicionado / Added
- Victory Diagnostics nível BASIC (feature `diagnostics`): telemetria JSONL por sessão, identidade do build (SHA-256), hashes de configuração e contabilidade de draws/dispatches.
- Workbench headless (`launcher/core`): manifesto de run, inspeção de cache somente leitura, reconciliação do ambiente efetivo, relatórios, esquemas JSON.
- Probe offline de tradução wave64 (`wave_probe`, ignorado por padrão).
- Documentação bilíngue e política de publicação.

### Alterado / Changed
- Ganchos de diagnóstico em `draw.rs`, `pipeline.rs`, `pipeline/make.rs`, `host.rs`.
- `Cargo.toml`: membro `launcher/core` e dependências `serde_json`, `sha2`.

### Conhecido / Known
- Renderização incompleta; quatro pipelines wave64 ainda recusados.
- Sincronização LDS entre duas wave32 pendente de decisão.
- RT bloqueado.