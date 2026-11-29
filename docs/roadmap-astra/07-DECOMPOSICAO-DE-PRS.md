# 07 — Decomposição em PRs

Cada PR é pequeno, tem um fator, fica atrás de um switch e é revertido com um `git revert`. "Medir" sempre significa o protocolo do doc 09 (pares ABAB ou A/B ao vivo, mediana, P95/P99, 1% e 0,1% lows, contagens de trabalho iguais).

---

## G0 — Baseline pareada e discriminadores (sem código)

- **Por que agora:** quatro respostas mudam a ordem de todo o plano: o regime (CPU × GPU), o slow mode, o maior bloco do submit e os eventos de PSO. B0 e B1 não são comparáveis (20 ms de diferença, perfil desconhecido).
- **O que faz:** ver doc 09 §2 (roteiro de uma sessão).
- **Saída:** a tabela de decisão do doc 06 §2, preenchida.
- **Se positivo:** seguir os ramos escolhidos. **Se inconclusivo** (dispersão entre pares maior que os efeitos): checar a RAM (P0), reduzir a instrumentação e repetir; não abrir PR de código.

---

## PR-01 — Slow mode (ESTABILIDADE #1)

### PR-01A (ramo contenção): admissão da COPY de texturas — A01
- **Por que agora:** é o maior custo isolado (frame 1,7–2× dirigindo). O G0 mostrou que o slow mode segue o `UPLOAD_AHEAD`.
- **Problema:** a COPY de texturas concorre com a DIRECT pelo link x8 e pela memória do card durante o streaming.
- **Mudança:** em `texture/ahead.rs`, trocar os limites fixos (`MOST` 96 MiB, `BATCH` 16 MiB/64) por uma admissão por **bytes em voo** ligada à ocupação da DIRECT. Exemplo: com a CPU esperando a GPU acima de X ms no último segundo, ou com a DIRECT ocupada acima de Y%, limitar a 8–16 MiB em voo e um lote por frame. O que não for admitido segue pela lista do passe, como antes. Switch `VICTORY_AHEAD_ADMIT` (nome a definir), desligado por padrão.
- **Ganho procurado:** espera da CPU pela GPU dirigindo de 33–50 → ≤ 5 ms/frame; D 8–11 → 13–16 fps.
- **Validar:** dirigindo no mesmo trajeto, A/B ao vivo (`--features ab`); `card_clock_line`; frames > 50 ms; slots mostrados com atraso.
- **Regressão a observar:** texturas aparecendo 1–2 frames depois (cinza/preto), pop-in, aumento de cópias dentro das listas de passe (G normal +).
- **Se positivo:** promover o padrão; ir ao PR-02. Medir de novo o slow mode no G1 (pode restar um componente de spill → A02).
- **Se negativo** (o slow mode cai pouco): o mecanismo não é a contenção sozinha → PR-01B.

### PR-01B (ramo spill): residência sob pressão — A02
- **Por que:** o G0 mostra slow mode sem relação com `UPLOAD_AHEAD`, ou o PR-01A só o reduziu.
- **Mudança, em duas fatias:** (1) sem código: `--set VICTORY_VRAM_ARBITER=1 --set VICTORY_LEVELS_ON_DEMAND=0` dirigindo, A/B de processo; (2) código: prioridade de residência por classe (generalizar `host.rs:510` `hot()`), aplicada nas criações (`resource.rs`, `shadow.rs`), nunca com `MakeResident` síncrono no submit.
- **Ganho procurado:** slow mode −50% em duração; local ≤ orçamento −2%.
- **Validar:** linha E1 (local/não local), calor de spill do E4, frames > 50 ms.
- **Regressão:** thrash (local acima do orçamento por mais de 5 s), P99 +10%.
- **Se positivo:** promover a prioridade; o árbitro só depois de A03. **Se negativo:** o slow mode tem outra causa (motor externo, fila de compute do título?). Fazer uma captura dirigida (Nsight GPU Trace no início do slow mode) **uma vez**, e seguir para o PR-02 sem bloquear o plano.

---

## PR-02 — O maior bloco serial do submit (FPS #1)

### PR-02A: esperas de dependência — A04 (se `waiting for flights` + settle ≥ 5 ms)
- **Por que agora:** é a família com a melhor prova de que corte vira FPS (3080: +16%) e ataca tempo **parado**, não processamento.
- **Problema:** fills e cópias esperam flights por declarações de escrita mais largas que a escrita real.
- **Mudança:** (1) usar a "blame line" existente para listar os três maiores bloqueadores por bytes esperados; (2) estreitar **uma** classe de declaração com prova, como fez o `GPU_RO_SKIP` (proteção da página, extensão escrita conhecida, read-only provado), com modo `..._CHECK` que verifica cada peça contra a declaração larga.
- **Ganho procurado:** espera −50%, frame −2 a −4 ms se CPU-crítico.
- **Validar:** no jogo, pares de processo; modo de checagem com 0 avisos; upcheck.
- **Regressão:** dados obsoletos (imagem), aumento de fills levados ao card (G +).
- **Se positivo:** a próxima classe de declaração. **Se negativo:** os bloqueadores são escritas reais; ir para A05.

### PR-02B: prova de limpeza local — A05 (se refreshes ≥ 8 ms)
- **Mudança:** commit 1 = P01 (remover os snapshots de `ahead` sem leitor, `host.rs:12549/12698`, `watch.rs:228`): certo e pequeno. Commit 2 = P04: no fallback de `update_ranges`, provar cada gap fora de `pending` com a mesma prova de época antes de `update_free`, em modo sombra primeiro (calcula sem pular e conta divergências).
- **Ganho procurado:** refreshes −2 a −3 ms.
- **Validar:** sombra 30 min com 0 divergência; depois ABAB.
- **Regressão:** bytes obsoletos (upcheck), custo da prova maior que o fallback.
- **Se positivo:** preparar A06/C1. **Se negativo** (provas positivas < 30%): C2 perde a premissa principal; reavaliar no G2.

### PR-02C: GPU-crítico (se G no replay ≥ 0,9 × frame)
- Ir direto ao PR-08 (A12/A14, pelo teto do replay). Os PRs de CPU descem de prioridade.

---

## PR-03 — Perfil de build (FPS, trilha paralela) — A07
- **Por que agora:** não conflita com nenhum outro PR. Ganha em toda a CPU da ponte, que é o recurso provavelmente crítico. Sem semântica.
- **Mudança:** commit 1: `lto = "thin"` no `[profile.release]`. Commit 2 (se o 1 passar): `lto = "fat"` + `codegen-units = 1`, medidos à parte. PGO só depois do G2.
- **Ganho procurado:** `preparing` −3 a −6%.
- **Validar:** os 3 gates de CI + testes em release; ABAB no jogo; tempo de build registrado.
- **Regressão:** qualquer teste falhando só com LTO (UB latente); build longo demais para o fluxo do usuário.
- **Se positivo:** manter; avaliar PGO com cenas de treino e de avaliação separadas. **Se negativo:** reverter; não insistir.

---

## G1 — Reavaliação
Repetir o G0 reduzido (cena estática + trajeto dirigindo + replay da mesma captura, se a mudança tocar a GPU). Recalcular o regime.

---

## PR-04 — ESTABILIDADE #2

### PR-04A: prontidão de pipelines — A08 (se Z0 ≥ 1 evento/min)
- **Por que agora:** depois do slow mode, é o que mais estraga o 0,1% low e a imagem (objetos faltando) dirigindo.
- **Mudança:** Z1 (telemetria por chave), se a atribuição faltar; depois Z2 (marca *done* só depois de um Load aceito) e Z3 (prefetch ordenado pela primeira demanda + contagem de prontidão no fim do loading).
- **Ganho procurado:** 0 Create/tradução e 0 draws descartados por PSO numa rota conhecida depois do preload.
- **Validar:** rota conhecida e rota nova; contadores; 1% e 0,1% lows; tempo até o controle.
- **Regressão:** loading mais longo, commit maior (linha E1), prefetch inútil.
- **Se positivo:** Z4 se houver disputa. **Se negativo:** os misses vêm de variantes geradas que a receita não captura; documentar e manter Z1.

### PR-04B: flicker de folhagem — A03 (se Z0 < 1 evento/min)
- **Mudança:** isolar qual dos três mecanismos é suficiente para o flicker (`POOL_SMALL` aceita A/B ao vivo), achar a corrida (exibição antes dos dados × devolução enquanto amostrado) e corrigir aquele mecanismo.
- **Ganho procurado:** religar pelo menos um dos três sem flicker; VRAM −0,8 a −3 GB.
- **Validar:** posições fixas, dirigindo pela vegetação, capturas fora do repo.
- **Se positivo:** desbloqueia A14. **Se negativo:** manter desligado; A14 fica limitado à VRAM atual.

---

## PR-05 — FPS #2
- O item restante de A04/A05. Depois, **C1 em sombra** (fundação de A06): o resumo por lista construído no Close, comparado com os walks atuais por submissão, sem ser usado.
- **Validar:** equivalência exata, resumo × walks, em 30 min; custo nas threads de lista menor que o custo dos walks no submit.
- **Se positivo:** C1 ativo (P02/P03/P05 caem juntos). **Se negativo:** A06 encolhe para P04 e fica assim.

---

## PR-06 a PR-13 (resumo; os detalhes estão nas fichas dos docs 04 e 05)

| PR | Conteúdo | Gate de entrada | Aceitação |
|---|---|---|---|
| PR-06 | O que restou entre A08 e A03; A09 se houver disputa | G1 | Fichas do doc 05 |
| PR-07 | A06-C2: refresh por evento em sombra → ativo | P04 com cobertura ≥ 30%; C1 ativo | ≥ 70% dos pedidos Evented, 0 divergência, refreshes −5 ms |
| PR-08 | A12 helpers **ou** A14 VRAM | Teto no replay > 2 ms (A12) ou > 3 ms (A14 com A03 feito) | Replay G −1/−3 ms com a mesma imagem |
| PR-09 | A16 recusas wave64 + revisão do `LEAVE_OUT` | A08 feito (o preload absorve a recompilação) | 0 recusas; o diferencial passa; registrar o débito de G |
| PR-10 | A13 upload | A02 feito; A06-C2 ativo para o diff fundido | Bytes −40%, G de upload −1 ms |
| PR-11 | A11 invalidação seletiva | Antes do próximo ciclo de mudanças no tradutor | 100% dos hits num build sem mudança de tradutor |
| PR-12 | A15 dois estágios | G3: CPU serial ainda crítico com A06 ativo | 0 deadlock em 60 min com injeção de falhas; C −3 ms |
| PR-13 | A17 wave64/mesh | A16 feito; tempo ativo no replay | Replay −0,5 ms com o diferencial exato |
