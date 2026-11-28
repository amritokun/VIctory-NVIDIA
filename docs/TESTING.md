# Testes / Testing

Nenhum teste precisa do jogo. / No test needs the game.

## Comandos / Commands

```powershell
cargo fmt --all -- --check
cargo test -p victory-shader wave64          # lowering wave64 (sintético)
cargo test -p victory-gpu --features diagnostics
cargo test -p victory-launcher-core          # Workbench: esquemas, hashes, cache, relatórios
cargo xtask policy                           # política de publicação. Hoje falha: bindings.ini não está na allowlist (ver PENDÊNCIAS no README)
```

Probe offline (ignorado): `wave_probe` com `WAVE_PROBE=<seu container>`. Veja README.

## Linha de base / Baseline

- Testes wave64: 23 passam, 1 ignorado (o probe).
- Formatação: o upstream tem diferenças de `rustfmt` em `xtask/src/policy.rs`; não reformatamos
  arquivos de terceiros para manter a história limpa.

## Não coberto / Not covered

- Execução real no jogo: exige o dump do usuário e não é um teste automatizado.
- Fidelidade visual contra console: não há referência automatizada.

## Revisão da documentação / Documentation review

```powershell
powershell -ExecutionPolicy Bypass -File scripts\check-docs.ps1
```
