# Victory Diagnostics (nível BASIC) / Diagnostics (BASIC level)

Ativado pela feature `diagnostics` (`cargo build --release -p victory --features diagnostics`).
Desativado, o caminho de draw não muda.

## Arquivos por sessão / Files per session

| Arquivo | Conteúdo |
| --- | --- |
| `telemetry.jsonl` | Eventos JSONL, esquema `victory.diag.v2`. Cabeçalho `SESSION_HEADER` com SHA-256 do build, hash de configuração e hash visual. |
| `session_summary.json` | Resumo: contadores, `closed` (verdadeiro só após `finish()`), `top_pipelines`, `failed_shaders`. Gravado a cada 60 frames e ao final. |
| `effective_env.json` | Variáveis que o processo efetivamente viu, com origem. |

- Rotação: `VICTORY_DIAG_MAX_MB` (padrão 256).
- Escrita em thread separada (canal `mpsc`); o caminho de draw só incrementa contadores atômicos.

## Contabilidade / Accounting

- `requested` = draws + dispatches + indirects conhecidos.
- Invariante: `requested = executed + unintentional + skips`.
- Resíduo de sessão aceito até `max(64, requested/1000)`. Resíduo por frame é deslocamento de fronteira, não erro.

## Códigos de descarte / Drop codes

`SHADER_TRANSLATION_FAILED`, `WAVE64_NO_LOWERING`, `UNSUPPORTED_OPCODE`, `PIPELINE_REFUSED`,
`PIPELINE_PENDING`, `PIPELINE_MISSING`, `BIND_FAILED`, `DESCRIPTOR_FAILED`,
`INTENTIONAL_LEAVE_OUT`, `RT_UNAVAILABLE`, `UNKNOWN`.

Os eventos não contêm conteúdo do jogo, só identificadores de pipeline e contadores.

## Limites / Limits

- Medição de ~30 µs por frame num teste sintético.
- Não é um perfilador de GPU; mede o que o tradutor decide.