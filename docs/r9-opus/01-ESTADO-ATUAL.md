# 01 — Estado atual do caminho crítico

Branch `docs/rtx4070-findings`, HEAD `6ce37af5d22b090f006e9b1a52ed343b9c6a5365` (confirmado com `git rev-parse`). Árvore de trabalho com as quatro pastas de estudo não rastreadas e esta pasta nova. Nenhum código foi alterado, compilado ou executado. Os caminhos abaixo são relativos a `crates/victory-gpu/src/` quando não indicado.

## 1. Fontes e limitações

| Material | Situação |
|---|---|
| Relatório original RTX 4070 (`docs/findings-rtx4070.md`) | Lido integralmente. **Não registra o commit medido.** |
| Auditoria R0–R7 (`docs/research/rtx4070-30fps/`, 12 arquivos) | Lida integralmente. |
| R8-A01 (`docs/r8/01-…`), R8-A02 (`docs/r8/02-…`), R8-A03 (`docs/r8/03-…`) | Lidos integralmente. |
| R8-A04 (`docs/r8-a04-graphics-engineering/`, 11 arquivos) | Lido integralmente. |
| Estudo Liberty (`docs/r8-liberty-study/`, 10 arquivos) | Lido integralmente (complementa A02). |
| Intervenções, regressões e experimentos anteriores | `docs/findings.md` (RX 7900 XTX, RTX 5070 Ti Laptop, RTX 5080, RTX 5090 D, RTX 3080), `docs/unified-memory-audit.md`, `docs/wave64-folded.md`, `docs/bug-journal.md` e os comentários de medição no código. |
| Nova baseline | **Não existe no repositório.** Por instrução do desenvolvedor a base é exclusivamente este repositório. Abri brevemente logs de execução fora do repo e os descartei: nenhum número deles é usado aqui. Todas as previsões são **provisórias** e partem dos números históricos. |
| Logs de profiling da RTX 4070 | Só como agregados no relatório. Não há trace, capture nem tabela por pipeline no repositório. |

Três limitações condicionam todo o resto:

1. **O relatório da 4070 não diz em que commit mediu.** O HEAD contém correções datadas de 28/11 que mudam o perfil de CPU, entre elas `VICTORY_GPU_RO_SKIP` (`shadow.rs:3636`, ligado por padrão). Na RTX 3080, essa correção cortou 74% dos fills de `card_steps` e de 4 a 13 ms de `preparing` (`docs/findings.md`, seção "Clipping GPU-read-only"). Se a medição da 4070 for anterior, a parte de CPU da baseline histórica está superestimada.
2. **"GPU ~48 ms" mistura execução, dreno e espera.** O próprio relatório registra WFI em 45–50% do frame e throughput de SM perto de 8%.
3. **O perfil medido é Series S com DLSS performance e FG desligado.** Os dados das outras placas usam Series X. Comparações entre rigs servem só para escala e tendência.

## 2. Mapa do caminho crítico

```
título (x86-64 nativo, N threads)
  │ chamadas D3D12.X de lista  ──► list/thin.rs (VICTORY_THIN=1 no launcher; padrão desligado, thin.rs:94)
  │                                 8 threads de gravação traduzem listas distintas em paralelo
  │ ExecuteCommandLists        ──► queue.rs:786 → queue/behind.rs (lane assíncrona, consumidor único)
  ▼
Host::submit (host.rs:8649) — UMA submissão por vez, sob o lock `submitted`
  1. contabilidade de upscaling / steps no card (card_steps, estágio 2 no launcher)
  2. espera de flights que ela lê; varredura periódica (settle a cada ~1,5 s)
  3. write watch: ask_once sobre os intervalos que a submissão refresca (host.rs:8853)
  4. bytes do título sob writes de flights (merge_under_writes)
  5. "lists' steps": run_deferred de cada lista → Batch (Refresh, Copy, Fill, Run…)
  6. flush dos refreshes (host.rs:12648): sift lock-free → ask_ahead → update em pool largo
  7. snapshots; "copies in the card's memory" (card_before/card_take: send own + compares)
  8. espera do heap pass (aside), ExecuteCommandLists, Signal, anotar flight
  ▼
fila DIRECT única (two_queues.rs:1-19: só um plano; todo trabalho do título vai para DIRECT)
  + fila COPY de texturas "ahead" (texture/ahead.rs; descriptor/host.rs:487)
  + fila COPY opcional de uploads (host/upq.rs, VICTORY_UPLOAD_QUEUE)
  ▼
relay (thread própria): fetch das peças alteradas → merge em memória do título (land.rs)
  ▼
present (host.rs, present_planes) → swap chain → DLSS SR (FG desligado para a meta)
```

### Execução CPU do título
Roda nativa em várias threads. Não é emulada e não aparece como gargalo em nenhuma medição do repositório. O que custa CPU é a ponte.

### Captura e gravação
Thin (`list/thin.rs`) serializa argumentos em palavras e traduz em 8 threads (`victory-list-*`). É paralelismo **efetivo**: na RX 7900 XTX, 36.000 chamadas e 230 ms de trabalho por frame foram distribuídos em 8 threads (`docs/findings.md`). Custo por draw nas threads de gravação: tabelas de descritores. Na RTX 5090 D, o maior lock restante foi o da fila de texturas (`descriptor/host.rs`, `TextureQueue`), com 226–277 ms de espera a cada 5 s.

### Preparação e submissão (o gargalo de CPU)
`Host::submit` é serial **por construção**: "One submission at a time from preparation to copy-back" (comentário em `host.rs`, perto de 8668). A lane assíncrona (`queue/behind.rs`) troca **quem** prepara. Não troca **quantas** threads preparam em série. Os workers (`wide_each_scoped`, aside, `ask_first`) dão paralelismo *dentro* de etapas, com fork-join a cada flush: na auditoria de memória unificada, §4.3 item 7, "2 a 4 ms por frame de 'woken, not running yet'".

Decomposição histórica do thread de submissão (por frame):

| Etapa | RTX 4070 + 5700X (relatório) | RTX 5090 D + 9800X3D (findings, Series X, 7.500 draws) |
|---|---:|---:|
| Total | 39–50 ms | 42,8–46,5 ms |
| Refreshes | 14–19 | 15,0–16,7 |
| Planejamento de steps no card | — | 6,7–7,8 |
| Cópias na memória do card | 6,4–7,8 | 6,5–7,0 |
| Write watch | ~4,6 | 4,2–4,7 |
| Bytes sob writes de flights | 2,7–4,9 | 2,5–3,4 |
| Envio das listas | — | 1,3–1,5 |
| Refreshes "known to copy nothing" | 85–89% (sem cópia) | 85–88% |

**Métrica derivada (minha):** custo do thread de submissão por draw ≈ 7,5–8,3 µs no 5700X (45–50 ms / 6.000 draws) contra ≈ 5,6 µs no 9800X3D (42,8 ms / 7.650). A razão de ~1,4× é compatível com a diferença de desempenho single-thread e de cache entre Zen 3 e Zen 5 X3D. **Consequência:** a 6.000 draws, 33 ms exigem ≤ 5,5 µs/draw (−30 a −35%). A 9.000 draws exigem ≤ 3,7 µs/draw (−55%). O custo escala com draws × bindings, não com bytes alterados. Esse é o defeito estrutural do lado CPU (doc 04).

### Coerência de memória
- **Granularidade:** a página de watch é de 64 KiB, com 16 partes de 4 KiB quando conhecidas (`watch.rs:198-216`). O journal é um `BTreeMap<página, asking>` global (`watch.rs:200`), espelhado num radix lock-free `WRITTEN_EPOCHS` (`watch.rs:292`, `:359`).
- **Prova de limpeza:** `Shadow::nothing_new` (`shadow.rs:6234`) responde **sem lock** quando não há `pending` sobreposto e a faixa foi perguntada na submissão (`ahead`), publicada (guard) ou é `owned`. Ela falha em bloco quando **qualquer** escrita de shader pendente intersecta a faixa (`shadow.rs:6252-6256`). Aí o refresh cai em `update_ranges` → `update_free` por gap → `watch::writes` → `copy_stale` (comparação de bytes).
- **Memória não vigiada** é copiada inteira a cada refresh (`shadow.rs:6362-6395`, ramo `NOT_WATCHED`).
- **Cópias no card** (`cards()`, `shadow.rs:275`): duas metades, com a CPU escrevendo staging e a GPU comparando por peça de 64 KiB depois das listas. Limites por orçamento: `default_card_limits_mb` (`shadow.rs:306`) e `default_window_card_mb` (`shadow.rs:663`).
- **Envio:** cópia título → lado CPU (refresh) → memória própria da submissão (`host/send.rs:1-20`, "send own") → cópia GPU para DEFAULT. São **três passagens** sobre os bytes sujos, duas delas na CPU.
- **Readback:** relay em thread própria. As threads de landing esperam bytes de entrada.
- **Autoridade por página (V2): não existe no HEAD.** Nenhum símbolo `authority` e nenhum switch `VICTORY_COHERENCE_V2` na árvore. O experimento que regrediu para 120–135 ms não está disponível para auditoria.

### Shadows, aliases, write watch, refreshes
Aliases (mesma memória física em vários VAs) e remaps forçam o caminho conservador (`watch.rs:2506`, `:3598`). Os motivos históricos de fallback da prova (4070, §4.3) por frame: writer GPU ~2.400, alias ~1.600, remap ~900, frio ~800, geração alterada ~500.

### Uploads e readbacks
Relatório: 26–28 MB/frame em 4,8–5,5 ms de GPU, no upload heap em RAM, lidos pelo link Gen3 x8. `VICTORY_SEND_BAR` (`host/send.rs:190-205`) já foi medido no repositório: 5,4 → 0,4 ms de GPU, mas CPU de 3 → 8–9 ms. Ficou desligado por isso, salvo quando o orçamento compartilhado é pequeno.

### Descritores
O heap pass corre ao lado (`host/aside.rs`), com join no Close/submit. `VICTORY_SPANS_QUICK`/`SYNC_FINE` vêm do launcher.

### Residência e VRAM (o subsistema menos tratado pelos estudos)
- A política de colocação é **por fração fixa do orçamento**: cópias até 18% (512–2048 MiB) e janelas até 9% (≤ 1024 MiB) em placas ≤ 12 GiB.
- **Levels on demand** (`tiles.rs:79-92`) é automático só para orçamento ≤ 8 GiB. **A RTX 4070 (orçamento ~10,3 GB) fica fora**, embora a própria contabilidade estime 2,2–3,0 GB de VRAM em níveis cuja memória o título não mapeou (`docs/unified-memory-audit.md` §5.1).
- `SetResidencyPriority` só existe atrás de `VICTORY_RESIDENCY_HIGH=1`, desligado (`host.rs:494-520`). Não há `Evict` nem `SetVideoMemoryReservation` em lugar nenhum.
- **Evidência local mais forte de todo o material**, numa RTX 4070 SUPER (classe 12 GB), registrada em `shadow.rs:284-292` e `:651-656`:
  - Com 5,7 GB de cópias na RAM do PC, os seis passes de compute mais pesados levavam 42, 32, 27, 22, 19 e 19 ms, a 3 fps.
  - Com 1.979 MB no card, os três mais pesados caíram para 0,19, 0,25 e 0,41 ms.
  - Com janelas a 1024 MiB no card, o jogo foi de 3 para 21–25 fps.
- **Os quatro estudos e a auditoria R0–R7 não usam essa evidência.**

### Barreiras, fences, filas
Uma fila DIRECT para todo o título. Cerca de 95% das barreiras do título são reais (relatório §5.4). Fences só são publicadas depois do envio. A regra de nunca esperar fence não enviada já está no texto do relatório e nas auditorias.

### ExecuteIndirect e mesh shaders
O clamp de argumentos é gravado na abertura do lote (`indirect.rs:387`, `indirect/batch.rs`). Gera ~43 + 18 + 13 trocas graphics↔compute por frame, a ≥ 4,4 µs cada, o que dá um **limite inferior** de ~0,33 ms. As ~530 trocas totais por frame somam ≥ 2,3 ms como limite inferior. O custo por chamada de EI é desprezível (~33 µs para 3.400 chamadas).

### Wave64, ray tracing, tradução, pipelines
- O wave64 emulado custa ~8,6 ms (categoria).
- Os 4 shaders recusados na 4070 (outras rigs: 22–24 programas sem lowering wave32, `emit/mod.rs:659`) têm o trabalho **descartado**: é um ganho falso que precisa ser pago de volta.
- O RT do fork custa CPU na RTX 5080 (+10 ms de landing e cópias). No perfil da 4070, o estado do RT não está documentado.
- Pipelines: os stalls de compilação são caudas, não mediana.

### Streaming
DirectStorage → zlib/BCPack → páginas físicas. As primeiras subidas de texturas vão para uma **fila COPY própria** (`texture/ahead.rs`, `VICTORY_UPLOAD_AHEAD`). Esse é o ponto que liga streaming ao barramento (doc 04, hipótese H-BUS).

### Present
Clock de frame livre; `Present(0, ALLOW_TEARING)`. O pacing não é o gargalo da média.

## 3. Trabalho fundamental × trabalho artificial

| Categoria | Fundamental (o console também faz) | Artificial (só existe por causa da ponte) |
|---|---|---|
| CPU | Lógica do título; gravação de comandos (tradução 1:1) | Prova de limpeza por refresh; write watch; merge sob writes; snapshots; send own; planejamento de card steps; join de heap pass; fork-join |
| GPU | Draws e dispatches do título **executando** | Cópias de upload (26–28 MB); compare/hash/prefetch; clamps de EI e suas trocas de subcanal; **leituras de shader pelo PCIe de cópias que não estão na VRAM**; dreno extra causado por dependências que só nós inserimos; emulação de wave64 (a parte não intrínseca) |
| Memória | Os ~13,5 GB do título | Lados CPU das cópias, janelas, staging de texturas, níveis de textura sem dados (2,2–3,0 GB de VRAM) |

**Ponto central:** a categoria "título na GPU, ~41 ms" do relatório **não é toda fundamental**. Parte dela é leitura pelo barramento de dados que a ponte deixou fora da VRAM, e parte é espera. A afirmação "mesmo com overhead zero o teto é ~24 fps" (relatório §3) só vale se os 41 ms forem execução intrínseca, e a evidência local da 4070 SUPER mostra que não são.

## 4. O que já saiu do caminho crítico, e o que só parece ter saído

| Mecanismo | Paralelismo em código | Efeito real sobre o caminho crítico |
|---|---|---|
| Thin (8 threads de lista) | Sim | **Efetivo** para gravação (medido na 7900 XTX). Não toca em `Host::submit`. |
| Lane assíncrona (`behind`) | Sim | **Troca de executor.** A produção continua serial sob `submitted`. Encurta o tempo de parede de quem chama, não o período. |
| Aside (heap pass) | Sim | Parcial: o join reaparece como "waiting for the heaps' records" (0,5–1,1 ms). |
| Refresh largo (pool) | Sim, dentro de um flush | Parcial: o fork-join custa de 2 a 4 ms por frame de espera para acordar threads. |
| Relay (copy-back) | Sim | **Efetivo:** na RTX 5080 o thread de submissão espera só 1–2 ms por ele. |
| Flights (LATE_WAIT estágio 3) | Sim | **Efetivo** para CPU/GPU, mas uma submissão de cada vez. |
| Fila COPY de texturas | Sim | **Pode ser prejudicial:** compete pelo link PCIe com as leituras de shader (doc 04, H-BUS). |
| `two_queues` | Só um plano | **Nenhum.** Todo o trabalho do título vai para DIRECT. |
