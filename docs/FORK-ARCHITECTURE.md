# Arquitetura / Architecture

## Visão geral / Overview

```
título (seu dump, local)  ──►  victory-loader  ──►  victory-hle / victory-core
                                                     │
                                  victory-shader ◄───┘  (recompilador: GFX10 → DXIL)
                                       │
                                  victory-gpu  (Direct3D 12 no host)  ──►  victory-diag (BASIC)
                                       │
                                  apps/victory  (executável `victory.exe`)

launcher/core  (Workbench headless: perfis, manifestos, cache, relatórios; não toca na GPU)
```

- **victory-shader** — tradução de programas de GPU. Caminho wave64 → wave32: `emit/lower.rs`
  decide por programa se roda em duas wave32 do host (com troca cross-half por LDS).
  `emit/mod.rs` seleciona a versão do host por programa; `emit/lds.rs` prova a ordenação de LDS.
- **victory-gpu** — backend Direct3D 12, pipelines, draw/dispatch. Com a feature `diagnostics`,
  contadores e ganchos de [DIAGNOSTICS.md](DIAGNOSTICS.md).
- **launcher/core** — Workbench headless. Não tem interface. Faz: perfil (`profile.v1`),
  manifesto de run (`run_manifest.v1`), inspeção de cache somente leitura, reconciliação de
  identidade (`effective_env.json` × manifesto), relatórios (`run_result.v1`, `agent_report.v1`,
  `comparison_report.v1`). Cada run tem pasta exclusiva; arquivos gravados uma vez.

## Chaves de identidade / Identity keys

- Build: SHA-256 do executável.
- Configuração: BLAKE3 sobre as variáveis `VICTORY_*` ordenadas, com cabeçalho de versão `v1`.
- Visual: subconjunto de variáveis de aparência (`VICTORY_WAVE_*`, `VICTORY_TEXTURE_*` e lista fixa).

Estas chaves entram no cabeçalho do telemetria e no manifesto; o cache de shaders usa o
próprio conteúdo traduzido.

## Pendente / Pending

- Identidade de faixa de ondas (wave range) no cache de shader — necessária antes de
  liberar a divisão wave64 em produção.