# 02 — Estado atual do emulador (HEAD confrontado com os estudos)

## 1. Revisão auditada

| Item | Valor |
|---|---|
| Branch | `docs/rtx4070-findings` |
| HEAD | `6603bd0048534f07e9d186520a97b0e0f13b4a4c`, "Add replay telemetry and a configurable deadline" |
| Árvore | Três arquivos modificados (`AGENTS.md`, `copystat.rs`, `host.rs`). O diff de código só troca `timing()` por `self::timing()` em três pontos de diagnóstico, sem efeito funcional. `docs/r16-capture-replay/` não rastreado. |
| R9 auditou | `6ce37af5` (9 commits atrás) |
| R10, R11, R12 auditaram | `878e464e` |
| R16 auditou | `2277b7ad` |

Commits posteriores ao R9 e o que cada um muda no roadmap:

| Commit | Conteúdo | Consequência |
|---|---|---|
| `c1fd1ffb` E1 | Linha de memória no release (`host/vram.rs::log`), atribuição por pool, `copystat/map.rs` | O "sem categoria" de ~21 GB agora é mensurável sem build de diagnóstico. **G0 deve lê-la.** |
| `0d263480` E2 | `tiles::levels_wanted`: limiar 8 → 12 GiB **só com `VICTORY_VRAM_ARBITER=1`**; o launcher força `LEVELS_ON_DEMAND=auto` quando o árbitro é ligado | **Conflito:** o launcher desligou levels on demand em 28/11 por *flicker de folhagem*. Ligar o árbitro reativa um defeito visual conhecido (ver §4). |
| `878e464e`, `4bdd3337`, `f3c38ec7` | Contabilidade de blocos de pool, mapeamentos e staging retido; docs R11 | Telemetria. |
| `52ee6a45` E3 | Trim de janelas ociosas e buffers especulativos (`ahead.rs`), sob o árbitro | Opt-in, sem medição publicada. |
| `e84bbdff` E4 | `host/vram.rs::decide/admission`: tetos dinâmicos de admissão de cópias e janelas por pressão e calor de spill, tick de 500 ms, histerese, espera crescente | Opt-in. **A prioridade de residência por classe pedida no prompt do R9 não foi implementada**: `host.rs:503-526` continua com um único `VICTORY_RESIDENCY_HIGH`, desligado. |
| `6603bd00` | Telemetria do replay: `gpu-timing.txt`, CPU do processo, memória, prazo configurável | O replay host passa a comparar GPU original × replay (critério de 10%) e a reportar RAM/VRAM/pagefile. É a ferramenta de validação GPU deste roadmap. |

## 2. Configuração efetiva de jogo (launcher `victory play`)

`apps/victory/src/play.rs:54-135` (`SETTINGS`). Itens que importam para desempenho e estabilidade:

| Switch | Valor | Leitura |
|---|---|---|
| `VICTORY_THIN` | 1 | Gravação paralela em 8 threads. |
| `VICTORY_RELAY=2`, `RELAY_COPY=1` | ligado | Copy-back fora do caminho crítico. |
| `VICTORY_CARD_STEPS` | 2 | Fills **e** cópias movidos para a GPU atrás de writers pendentes. O R12 propõe medir o estágio 1 como se fosse novo: ele já está ligado no launcher. |
| `VICTORY_INDIRECT_BATCH=2`, `INDIRECT_WINDOW=1` | ligado | Clamps em lote: parte de H1 já existe. |
| **`VICTORY_UPLOAD_AHEAD`** | **1** | **Fila COPY própria para primeiras subidas de texturas** (`texture/ahead.rs`; padrão do código: desligado). Até 96 MiB em voo, lotes de 16 MiB/64 texturas. É o único tráfego de cópia concorrente que cresce com o streaming, ou seja, dirigindo. |
| `VICTORY_LEVELS_ON_DEMAND` | **0** | "Off again (2026-11-28) while foliage flickers in play". |
| `VICTORY_POOL_SMALL` | **0** | Medido numa RTX 2060: ~10 → 13 fps e −800 MB de VRAM; desligado porque "trees flashed in and out". |
| `VICTORY_SAMPLED_EVICT` | **0** | Desligado por flicker de folhagem. |
| `VICTORY_LEAVE_OUT` | 2 hashes | Dois passes **omitidos de propósito** (relocação facial e heat haze). Carga menor que a do console. |
| `VICTORY_BVH_MISS=1`, builder desligado | — | O construtor de RT não roda e seus dispatches contam como `DROPPED` (`draw.rs:4697-4705`). |
| `VICTORY_PIPELINE_BOOK` | 1 | Receitas gravadas para `warm`. |
| `VICTORY_ALLOCATOR_TRIM`, `SLOT_EVICT`, `BUDGET_PACK` | 1 | Pilha de memória ativa. |
| `VICTORY_VRAM_ARBITER` | ausente → **desligado** | E2–E4 inativos no jogo. |
| `VICTORY_RESIDENCY_HIGH` | ausente → desligado | Sem prioridade de residência. |

## 3. O que já está implementado (e não deve voltar a ser proposto)

| Mecanismo | Onde | Proposto como novo por |
|---|---|---|
| Prova de limpeza lock-free por época de página | `watch.rs` `WRITTEN_EPOCHS`, `shadow.rs:6288` `nothing_new` | A01.3, R1, R8.1 parcialmente |
| Write watch em lote por submissão | `watch::ask_once` | — |
| Filtro de overlap do merge sob writes | `shadow.rs` merge | — |
| Recorte GPU-read-only (`VICTORY_GPU_RO_SKIP`, ligado) | `shadow.rs` `shader_writes`, `xmem.rs` | — (é a evidência mais forte de que remover dependência falsa move FPS: RTX 3080, +16%) |
| Envio por runs alterados + scatter de words | `host/send.rs:351` `take` | Relatório §5.6 ("blocos inteiros de 64 KiB") está **desatualizado** |
| GPU_UPLOAD seletivo | `host/send.rs:213` `on_card` | A01.4, §11 |
| Compare/hash em lote, prefetch com barreira estreita | `host.rs` card_before/relay | A04.2 parcialmente |
| Card steps estágios 1 e 2 | `host/card_steps.rs` | R12 #1 |
| Clamps em lote e janela de indiretos | `indirect/batch.rs` | A03.3 parcialmente |
| Caches de pipeline L1/L2/L3, prefetch early, warm/preload, workers abaixo do normal | `shader_cache.rs`, `pipeline/known.rs`, `pipeline/library.rs`, `pipeline/make.rs:877-906` | R11 em parte |
| Livro-razão de memória, trims, tetos dinâmicos de VRAM | `host/vram.rs` (E1–E4) | R9 V1 |
| A/B ao vivo no mesmo processo (`VICTORY_AB`) | `ab.rs`; release com `--features ab` | — (nenhum estudo o usa) |
| Replay host com experimentos de teto (`--buffers vram`, `--skip-clamps`, `--skip-hash-passes`, `--no-barriers`, `--compare`) | `replay/`, `docs/replay.md` | R16 propõe infraestrutura nova |
| Recuo de OOM dos pools, defaults para host pequeno | `pool.rs`, `residency.rs` (bug-journal 28–29/11) | — |

## 4. O que **não** está implementado

| Item | Evidência no código |
|---|---|
| LTO / codegen-units no release | `Cargo.toml:72-73`: só `debug = "line-tables-only"` |
| Prioridade de residência por classe | `host.rs:503-526`, chave global única |
| Refresh por evento / resumo por lista | `host.rs:12458` `refresh_front`, `:12686` `flush_all` |
| Remoção dos snapshots sem leitor (R10 P01) | `host.rs:12549`, `:12698` chamam `watch::ahead_snapshot_into` |
| Reuso de `copy_spans` duplicado (R10 P02) | `host.rs:8738` e `:8877` |
| Coalescência de miss L1 | `shader_cache.rs:393-431` lê, falha e chama `convert_and_store` sem trava por chave. Mas `Shader` memoiza por objeto: a duplicata exige dois objetos distintos com o mesmo container ao mesmo tempo. |
| Marca de warm verificada por entrada | `warm.rs:273` `fill_library` + `known.rs:308` `keep_library() -> ()`; com `VICTORY_WARM_SHARED=1`, a marca vem depois de um save do arquivo, não de um Load verificado |
| Correção das recusas wave64 | `emit/mod.rs` (4 programas na 4070 histórica) |

## 5. Comportamento de pipelines no HEAD (relevante para a hipótese do usuário)

- `make::ready` (`pipeline/make.rs:575`): uma PSO **gráfica** ausente espera dentro de um orçamento do frame e, se não ficar pronta, **o draw é descartado** (`dropped_draws`). Uma PSO de **compute** pode ser feita inline ou esperada (houve uma espera de 4,4 s registrada). Ou seja, miss em gameplay vira **ou stutter, ou objeto faltando**. O `troubleshooting.md` confirma: "Faces or objects missing on the first loads: shaders not built yet".
- Workers: `(lógicos × 2/3).clamp(2,16)` → **10 threads no 5700X**, abaixo do normal (`make.rs:877-906`). Prioridade baixa não impede disputa de núcleo SMT com o thread de submissão.
- O painel (`host/panel.rs:760`) mostra `SHADERS STILL COMPILING` quando `making > 0`. Na cena R10 de 75 ms, `making == 0`: **a compilação não explica o FPS daquela cena estática**.

## 6. Baselines disponíveis e o que elas valem

| ID | Origem | Cena e configuração | Frame | Partes | Commit |
|---|---|---|---|---|---|
| B0 | `findings-rtx4070.md` | Cena pesada a pé, Series S, 1080p→1440p, DLSS Performance, FG off, ~6.000 draws | 53–58 ms (17–19 fps) | C 39–50 (45), G ~48 (85–89% ocupada), bolha 5–7 | **Desconhecido**, provavelmente anterior ao `GPU_RO_SKIP` (28/11) |
| B0-D | idem | Dirigindo / áreas densas ("slow mode") | 90–125 ms (8–11 fps) | Todo passe 1,7–2×; CPU espera a GPU 33–50 ms | idem |
| B1 | Usuário, citada pelo R10 | Cena "fornecida", 8.263 operações gráficas/frame | **74,8–77,3 ms (~13 fps)** | DIRECT ociosa ~12 ms/frame pelo card clock (≈84% "busy", que inclui esperas); `making == 0`; 68 descartes/frame | ~`878e464e` (não confirmado); perfil não registrado |
| X-3080 | `findings.md` | RTX 3080, Series X, DLSS Perf, 5.050 draws | 46,0 → 40,6 ms com `GPU_RO_SKIP` | `waiting for flights` 8,6 → 0,4 ms | HEAD de 28/11 |
| X-4070S | `shadow.rs:284-292`, `:662-665` | RTX 4070 SUPER | 3 → 21–25 fps | Por colocação de cópias e janelas no card | 26/11 — **já incorporado nos defaults atuais** |

**Fato que desmonta a premissa do R9:** a evidência "3 → 21–25 fps por colocação" é exatamente o que fixou os defaults atuais (`default_card_limits_mb`: 18% do orçamento, 512–2048 MiB; `default_window_card_mb`: 1024). Ela prova que colocação importa. **Não prova que ainda resta ganho de colocação no HEAD.** Esse resto só pode ser medido (replay `--buffers vram`).

**Fato que desmonta a comparabilidade:** B1 é 20 ms pior que B0 com 37,7% mais operações. Sem perfil e commit pareados, **não sabemos se o emulador regrediu, se a cena é outra ou se o perfil é Series X**. O G0 resolve isso antes de qualquer PR.

## 7. Instrumentos já disponíveis no release (custo zero de código)

| Linha / ferramenta | Origem | Mede |
|---|---|---|
| `preparing per frame, the submitting thread` | `host.rs:11746` `submit_split_line` | Write watch, merge sob writes, refreshes (flushes, "known to copy nothing"), snapshots, cópias no card, envio, espera do lock, **waiting for flights**, heap records |
| `the card's clock per frame` | `host.rs:1107` `card_clock_line` | DIRECT ociosa, ociosa atrás do submit, **CPU esperando a GPU** (assinatura do slow mode: 2 → 33–50 ms) |
| Linha de memória E1 | `host/vram.rs::log` | Commit, privado, título, ponte, sem categoria, VRAM local/não local |
| `draws dropped for pipelines not made yet` | `pipeline/make.rs:641` | Draws perdidos por PSO não pronta |
| `VICTORY_AB=<s>,<switch>` | `ab.rs` (release com `--features ab`) | A/B ao vivo no mesmo trecho; `UPLOAD_AHEAD`, `JOIN_PARTS`, `ASYNC_SUBMIT`, `POOL_SMALL` e outros aceitam |
| Replay host | `victory replay` (build diag) | G puro da captura, tetos por experimento, comparação de imagem |
| `nvidia-smi` | externo | Largura do link sob carga, BAR, potência |
