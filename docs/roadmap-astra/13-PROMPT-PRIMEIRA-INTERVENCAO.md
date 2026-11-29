# 13 — Prompt da primeira intervenção (PR-01A)

> **Pré-condição obrigatória.** Use este prompt só se o G0 (doc 09 §2, passo 4) mostrou que o slow mode segue `VICTORY_UPLOAD_AHEAD`: nas fases com `=1`, a espera da CPU pela GPU (`card_clock_line`, "stood waiting for the card") ou os frames > 50 ms ficaram ≥ 2× os das fases com `=0`.
> **Se o G0 deu negativo,** a primeira intervenção é o PR-01B (doc 07). **Se não houve slow mode,** é o PR-02 escolhido pela linha do submit.

---

## Prompt

Você vai implementar o **PR-01A: controle de admissão da fila COPY de texturas** no VIctory-NVIDIA. Parta do HEAD em checkout (o roadmap foi escrito sobre `6603bd00`) e registre o hash.

Antes de escrever código, leia:
- `AGENTS.md` (regras da casa);
- `docs/architecture.md`;
- `docs/roadmap-astra/05-RANKING-GANHOS-ESTABILIDADE.md` (ficha A01);
- `crates/victory-gpu/src/texture/ahead.rs` inteiro;
- `crates/victory-gpu/src/host.rs` perto de `CARD_CLOCK_US` (~1025–1120) e `card_clock_line`;
- `crates/victory-gpu/src/ab.rs`.

### Regras da casa (resumo)
- Nada do título entra no repositório.
- Não rode `cargo fmt` e não reformate linhas que não mudou.
- Nenhuma dependência nova: o `Cargo.lock` entra na identidade do tradutor.
- Todo `unsafe` novo leva `// SAFETY:`.
- Switches lidos pelos helpers de `switch.rs`, cacheados em `OnceLock`. Aqui, **também** por `crate::ab::pick` sob `cfg(any(feature = "diagnostics", feature = "ab"))`, como `ahead::on()` já faz, para permitir A/B ao vivo.
- Mutex envenenado → `.unwrap_or_else(|e| e.into_inner())`. Nenhum `unwrap()` em thread do título.
- O módulo modificado mantém o `//!` explicando o porquê, com a evidência.

### Problema
O launcher liga `VICTORY_UPLOAD_AHEAD=1`. As primeiras subidas de texturas vão para uma fila COPY própria, até `MOST` = 96 MiB em voo, em lotes de `BATCH` = 16 MiB/64 texturas enviados um atrás do outro pelo worker (`Worker::work`). Dirigindo, o streaming mantém essa fila ocupada, e ela concorre com a fila DIRECT pelo link PCIe (Gen3 x8 no rig) e pela memória do card. O G0 mostrou que o "slow mode" (todo passe da DIRECT 1,7–2× mais lento, CPU esperando a GPU 33–50 ms/frame) segue esse switch. Precedente: uma COPY dedicada para uploads já deixou todo passe ~2× mais lento (`docs/findings-rtx4070.md` §5.6).

Desligar o switch não é a correção: ele existe para que um slot não apareça preto ou cinza no frame que precisa da textura (ver o `//!` de `ahead.rs`).

### Objetivo
Manter o benefício visual do upload antecipado e **impedir que a COPY de texturas ocupe o barramento enquanto a DIRECT está sob contenção**.

### Mudança (switch `VICTORY_AHEAD_ADMIT`, desligado por padrão)

1. **Sinal de contenção, sem lock, fora do thread de submissão.**
   - Some num atômico próprio (não reutilize nem zere `CARD_CLOCK_US`, que a linha de log consome com `swap`) o tempo em que o thread de submissão esperou a GPU, no mesmo ponto em que `CARD_CLOCK_US[2]` é incrementado (`host.rs` ~1054).
   - Uma função pura `fn contended(waited_us_last_s: u64, frame_us: u64) -> bool` decide: contenção quando a espera passa de uma fração do frame (`VICTORY_AHEAD_ADMIT_WAIT_PCT`, padrão 25%).
   - O worker de `ahead.rs` lê o sinal uma vez por lote, a partir de uma janela deslizante de ~1 s atualizada no present ou no próprio worker. Nunca tome um lock que `Host::submit`, o relay ou as threads de lista esperem.
2. **Admissão.** Com contenção:
   - o teto em voo de `claim` cai de `MOST` para `VICTORY_AHEAD_ADMIT_MB` (padrão 16 MiB);
   - o worker envia no máximo um lote por intervalo de present (ou um lote por N ms, `VICTORY_AHEAD_ADMIT_GAP_MS`, padrão 33), em vez de lotes um atrás do outro;
   - o que `claim` recusar segue pelo caminho atual (`turned_down` → upload gravado na lista do passe), exatamente como hoje acima de `MOST`.

   Sem contenção, o comportamento é **idêntico** ao atual.
3. **Histerese.** Sair do modo contido só depois de 2 s abaixo do limiar, para não oscilar a cada frame.
4. **Telemetria (release).** Acrescente aos `STATS` de `ahead.rs`, ou a uma linha a cada 5 s no estilo das linhas do host: tempo em modo contido, bytes adiados para listas por contenção e lotes espaçados. Um campo a mais na linha existente de uploads ahead, se houver, é melhor que uma linha nova.

### Fora do escopo (registre `shortcut:` se tocar)
- Mudar a prioridade da fila COPY (`D3D12_COMMAND_QUEUE_PRIORITY`) é um experimento separado, depois deste.
- Mover as cópias de textura para a DIRECT.
- Qualquer mudança em `send.rs`, `upq.rs` ou na política de VRAM.

### Invariantes
1. Nenhum byte muda: só o **momento** e a **fila** de uma cópia que já existiria.
2. `listed()` e `drain()` mantêm a semântica: uma cópia em voo ainda roda antes do upload gravado na lista.
3. Com `VICTORY_AHEAD_ADMIT` desligado, o caminho é idêntico byte a byte e decisão a decisão (os testes existentes, `a_placed_texture_is_filled_ahead_of_the_lists` e `drain_waits_until_then_callbacks_have_run`, passam sem mudança).
4. Nenhuma espera nova no thread de submissão ou nas threads do título.

### Testes (passam num runner sem GPU nem título)
- `contended`: abaixo e acima do limiar, frame zero, saturação. Nomes no estilo da casa (`a_quiet_card_admits_everything`, `a_waiting_submitter_holds_uploads_back`).
- Histerese: entra imediatamente, sai só depois de 2 s abaixo.
- Teto de `claim`: com contenção, recusa acima de 16 MiB em voo; sem contenção, recusa só acima de `MOST`.
- Ritmo do worker: com contenção, dois lotes prontos não saem no mesmo intervalo (teste com relógio injetado, sem dormir de verdade).

### Antes de cada commit
- `cargo clippy --workspace --all-targets --locked -- -D warnings`
- `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`
- `cargo test --workspace --locked`
- `cargo xtask policy --staged`

### Validação no rig (o usuário executa)
1. Build: `cargo build --release --locked -p victory --features ab`.
2. Dirigindo, no trajeto do G0 (BM-3), ≥ 8 min: `--set VICTORY_AB=20,VICTORY_AHEAD_ADMIT` (mantendo `UPLOAD_AHEAD=1` do launcher).
3. Comparar por fase: "stood waiting for the card", frames > 50 ms, mediana e P95 do frame, a nova telemetria.
4. Run de correção separado: 5 posições fixas em movimento lento; contar slots exibidos tarde e texturas cinza/pretas (capturas fora do repositório).
5. A pé (BM-2), 2 min com o switch ligado: confirmar que nada muda fora do streaming.

### Aceitação
- Dirigindo: espera da CPU pela GPU ≤ 5 ms/frame mediana, ou −70% contra as fases desligadas.
- Frames > 50 ms: −50%.
- P95 do frame dirigindo melhor; a pé, sem diferença além da dispersão.
- Primeira exibição de textura atrasada ≤ 2 frames no P95; nenhuma textura faltando por mais de 1 s.

### Abandono
- O slow mode não muda com o switch (o G0 enganou, ou a causa é mista): reverter e passar ao PR-01B.
- Pop-in visível e persistente que nenhum ajuste de `ADMIT_MB`/`GAP_MS` remove sem devolver o slow mode.

### Rollback
`VICTORY_AHEAD_ADMIT` desligado (o padrão) restaura o comportamento. A promoção a padrão em `play.rs` `SETTINGS` é um commit separado, só depois da aceitação.

### Entregue
Os hunks, o hash de base, o resultado dos 4 comandos de CI, a lista exata de switches novos com padrões e uma nota de 5 linhas sobre o que observar no rig. Não mude o `docs/roadmap-astra/` além de registrar o resultado no fim do doc 12, se o usuário pedir.
