# 03 — Matriz de evidências

Classes: **L** = medição local identificada (rig, data ou log); **C** = código do HEAD `6603bd00`; **E** = projeto externo citado pelos estudos (não reverificado); **I** = inferência. Estado: **Válida**, **Colhida** (já incorporada no HEAD; não é ganho futuro), **Desatualizada**, **Hipótese**, **Contradita**.

| # | Afirmação | Fonte | Classe | Estado | Usada em |
|---|---|---|---|---|---|
| EV01 | Cena B1: 74,8–77,3 ms, 8.263 operações/frame, DIRECT ociosa ~12 ms, `making == 0`, 68 descartes | R10 (usuário) | L | Válida, sem perfil nem commit | Baseline de planejamento |
| EV02 | B0: 55 ms, C 45, G 48, bolha 5–7, ~6.000 draws | Relatório §3 | L | **Desatualizada** (commit desconhecido, provavelmente pré-`GPU_RO_SKIP`) | Referência histórica |
| EV03 | Slow mode: todo passe 1,7–2×, dirigindo, some ao parar; CPU espera a GPU 33–50 ms; potência 75 → 95 W | Relatório §6 | L | Válida (histórica); presença no HEAD não confirmada | A01/A02 |
| EV04 | COPY dedicada para uploads: todo passe ~2× e slow mode permanente | Relatório §5.6 | L | Válida | A01 (contenção) |
| EV05 | O launcher liga a COPY de texturas (`UPLOAD_AHEAD=1`), até 96 MiB em voo | `play.rs:71`, `texture/ahead.rs:33-36` | C | Válida | A01 |
| EV06 | VRAM a ~98% do orçamento, 3,5–6,3 GB de recursos da GPU na RAM | Relatório §8 | L | Válida (histórica) | A02 |
| EV07 | Colocação: 3 → 21–25 fps na 4070 SUPER | `shadow.rs:284-292` | L | **Colhida**: definiu os defaults de 18%/1024 MiB | — |
| EV08 | Levels on demand economizaria 2,2–3,0 GB | `unified-memory-audit.md` §5.1 | C+I | Válida, mas **bloqueada** por flicker (`play.rs:91-92`) | A03 → A14 |
| EV09 | `POOL_SMALL`: 10 → 13 fps, −800 MB (RTX 2060) | `play.rs:96-100` | L (outro hw) | Válida, bloqueada por flicker | A03 |
| EV10 | `GPU_RO_SKIP`: +16% FPS, `waiting for flights` 8,6 → 0,4 ms, fills −74% (RTX 3080) | `findings.md` | L | **Colhida**; prova o valor da família A04 | A04 |
| EV11 | Settle de 226–326 ms preso num fill de 0x20 bytes atrás de 174 MB declarados (5070 Ti) | `findings.md` | L | Colhida pelo `GPU_RO_SKIP`; o padrão pode ter outras instâncias | A04 |
| EV12 | Refreshes 14–19 ms, 85–89% sem cópia, 9–11k/frame | Relatório §4 | L | Válida (histórica); a proporção no HEAD está na linha do submit | A05/A06 |
| EV13 | Fallbacks da prova: writer GPU ~2.400, alias ~1.600, remap ~900, frio ~800, geração ~500 por frame | Relatório §4.3 | L | Válida (histórica) | A05 (P04 ataca "writer") |
| EV14 | Prova falha em bloco quando qualquer `pending` intersecta a faixa | `shadow.rs:6288` `nothing_new` | C | Válida | A05 (P04) |
| EV15 | Snapshots de `ahead` sem leitor (2 por submissão) | `host.rs:12549`, `:12698` | C | Válida; economia certa, pequena | A05 (P01) |
| EV16 | `copy_spans` reconstruído duas vezes com ASK_FIRST | `host.rs:8738`, `:8877` | C | Válida; ASK_FIRST é desligado por padrão, cobertura baixa | A05 (P02) |
| EV17 | Release sem LTO e com CGU padrão | `Cargo.toml:72-73` | C | Válida | A07 |
| EV18 | Helpers GPU 8,6–9,8 ms; compare 548 → 96 dispatches | Relatório §5.6 | L | Válida (parte colhida) | A12 |
| EV19 | ~74 trocas graphics↔compute/frame causadas pelo clamp, ≥ 4,4 µs cada | Relatório §5.5-5.6 | L | Válida (limite inferior ~0,33 ms) | A12 |
| EV20 | Uploads 26–28 MB/frame, 4,8–5,5 ms de GPU em Gen3 x8 | Relatório §5.6 | L | Válida; a fração de padding é desconhecida | A13 |
| EV21 | "O anel sobe blocos inteiros de 64 KiB" | Relatório §5.6 | L | **Contradita** pelo `send::take` (runs + scatter) | — |
| EV22 | `SEND_BAR`: GPU 5,4 → 0,4 ms, CPU 3 → 8–9 ms | `host/send.rs:190-205` | L | Válida | A13 (só por classe) |
| EV23 | Link Gen3 **x8** | Relatório §1 | L | Válida até ser rechecada | P0 (hardware) |
| EV24 | Mesh ~19,8 ms, ~86% em pipelines "esperando"; top 60 sem LDS | Relatório §5.3 | L | Válida, não certificada | A17 (baixa prioridade) |
| EV25 | wave64: 212 de 227 barreiras necessárias; otimizações conservadoras sem delta | Relatório §5.7 | L | Válida | A17 (teto 1–3 ms) |
| EV26 | 4 programas wave64 recusados, trabalho descartado | Relatório §5.7 | L | Válida (histórica); a contagem no HEAD não é conhecida | A16 |
| EV27 | `LEAVE_OUT` omite 2 passes; o construtor de RT está desligado | `play.rs:124`, `draw.rs:4697` | C | Válida | A16 (débito), projeções |
| EV28 | V2 por página: 45 → 120–135 ms de preparação, cobertura 0,05–0,44% | Relatório §7 | L | Válida | Rejeição da V2 |
| EV29 | Deadlock por fence não enviada sob lock | Relatório §7.1 | L | Válida; regra mantida | Invariante |
| EV30 | PSO gráfica não pronta → draw descartado; compute pode esperar segundos (4,4 s registrados) | `pipeline/make.rs:575-640` | C+L | Válida | A08 |
| EV31 | 10 workers de PSO abaixo do normal no 5700X | `make.rs:1601-1606`, `:877` | C | Válida | A09 |
| EV32 | Marca de warm não comprova Store/Serialize por entrada | R11, `warm.rs:273`, `known.rs:308` | C | Válida (`WARM_SHARED` atenua) | A08 |
| EV33 | L1 invalidado por qualquer mudança em `victory-shader/src`, `Cargo.lock` ou toolchain | `victory-gpu/build.rs:17-28` | C | Válida | A11 |
| EV34 | Loads tardios de PSO early coincidiram com 3–15 fps por 30–45 s (RTX 3060) | `make.rs:779` (comentário) | L (outro hw) | Válida como mecanismo | A08 |
| EV35 | Stutters p95/p99 de 120–190 ms com a GPU **ociosa** | Relatório §8 | L | Válida; a causa (memória/streaming/PSO) não foi isolada | A08/A02 |
| EV36 | Commit ~45 GB, privado ~23 GB, ~21 GB sem categoria; ao abrir: ~24 GB de commit, ~20 GB de RAM, ~10 GB de VRAM | Relatório §8, R9 doc 10 | L | Válida; E1 agora atribui | A02 |
| EV37 | Corrupção de leitura em cache (zlib `0x8007000D`) após mudança de BIOS | Relatório §9 | L | Válida | P0 (hardware) |
| EV38 | `CARD_AWAKE` 19,0 → 17,4 fps | `play.rs:65-67` | L | Válida | Postergada |
| EV39 | Replay host com equivalência byte a byte no teste sintético, telemetria de GPU com critério de 10% | `docs/replay.md`, `6603bd00`, usuário | L+C | Válida | Validação de A12/A13/A14/A17 |
| EV40 | 5700X ≈ 7,5–8,3 µs/draw de submit; 9800X3D ≈ 5,6 | R9 (derivada de B0) | I | Hipótese (proporcionalidade não testada) | Limite estrutural |
| EV41 | Uma única submissão por vez, "from preparation to copy-back" | `host.rs` (~8669) | C | Válida | A15, limite estrutural |
| EV42 | E4 sem prioridade de residência por classe | `host.rs:503-526` | C | Válida | A02 |
| EV43 | Lazy copy-back: 1,7–2× o custo eager (outro tree) | `unified-memory-audit.md` | E | Válida | Rejeitado |
| EV44 | Offloading: 0–2 ms de serviço CPU transferível | R12 | I | Hipótese bem argumentada | Postergado |

## Lacunas que mudam a ordem do roadmap (todas fechadas pelo G0)

| Lacuna | Por que muda a ordem | Instrumento |
|---|---|---|
| L-1: G puro de B1 | Decide se o próximo ganho de CPU chega ao frame | Replay `--loops 21` |
| L-2: o slow mode existe no HEAD, e com qual causa | Decide o PR-01 (A01 × A02 × nenhum) | `VICTORY_AB=20,VICTORY_UPLOAD_AHEAD` dirigindo + `card_clock_line` |
| L-3: a divisão do submit no HEAD | Decide o PR-02 (A04 × A05) | `submit_split_line` |
| L-4: eventos de pipeline em gameplay | Decide se A08 vem no PR-04 | Linhas de drop/making, contadores L1 |
| L-5: spill quente restante | Decide o valor de A02/A14 | Replay `--compare --buffers vram`; linha E1 |
| L-6: largura do link | Covariável de tudo | `nvidia-smi` |
| L-7: perfil de B1 | Torna B0 e B1 comparáveis | F1 + log |
