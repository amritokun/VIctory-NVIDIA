# 12 — As cinco primeiras intervenções

Pré-requisitos: P0 (RAM estável, link registrado) e G0 (doc 09 §2). O G0 não é uma intervenção: é a régua das cinco.

## Por que esta ordem

| Posição | PR | Classe | Motivo da posição |
|---|---|---|---|
| 1 | **PR-01: slow mode** (A01 ou A02) | Estabilidade | O maior custo isolado (frame 1,7–2× dirigindo). O mecanismo mais provável (COPY de texturas ligada pelo launcher) é testável ao vivo em minutos, e a correção não toca bytes. Corrigir antes de medir CPU evita que um regime instável contamine todas as comparações seguintes. |
| 2 | **PR-02: maior bloco serial do submit** (A04 ou A05) | FPS | Na cena pesada a CPU é a candidata a gargalo (a DIRECT fica ociosa ~12 ms). Atacar o maior bloco medido, e não o mais fácil. A04 primeiro se as esperas forem grandes: é a família com prova de que corte vira FPS (+16%). |
| 3 | **PR-03: perfil de build** (A07) | FPS (paralela) | Não conflita com nada e multiplica qualquer ganho de CPU. Está aqui pelo alcance (toda a CPU da ponte), não pela facilidade; se não mostrar ganho, sai sem custo. |
| — | **G1** | Gate | Com o slow mode resolvido e o submit menor, o gargalo pode ter passado para a GPU. Reavaliar antes de investir mais em CPU. |
| 4 | **PR-04: pipelines** (A08) **ou flicker** (A03) | Estabilidade | Pipelines entram aqui se o Z0 mostrar eventos em gameplay (objetos faltando, stalls). Senão, o flicker, que bloqueia a VRAM. |
| 5 | **PR-05: segundo bloco serial + C1 em sombra** | FPS | Prepara A06, a maior alavanca estrutural de CPU, com prova de equivalência antes de qualquer ativação. |

Por que **não** outras no lugar:
- **A06 (C2) antes:** maior potencial de CPU, mas é de alto risco e depende da cobertura que P04 e C1 revelam. Começar por ele repetiria o erro da V2.
- **A14 (VRAM) antes:** a evidência mais citada (4070 SUPER) já está colhida, e a VRAM livre está presa pelo flicker. Só com o teto do replay.
- **A12 (helpers) antes:** só vale se a GPU limitar; o replay decide no G0.
- **A16 (correção wave64) antes:** é débito (piora G) e recompila tudo; vem depois da prontidão de PSO.
- **A15 (dois estágios):** o maior risco de deadlock do plano.

---

## PR-01 — Slow mode

| Campo | PR-01A (contenção) | PR-01B (spill) |
|---|---|---|
| Gatilho | G0: o slow mode segue `UPLOAD_AHEAD` | G0: slow mode presente e indiferente ao switch |
| Mudança | Admissão por bytes em voo na COPY de texturas, ligada à ocupação da DIRECT (`texture/ahead.rs`) | `VRAM_ARBITER=1` + `LEVELS_ON_DEMAND=0` (sem código); depois, prioridade de residência por classe (`host.rs:510`) |
| Ganho buscado | Dirigindo: 8–11 → 13–16 fps; espera CPU→GPU ≤ 5 ms | Slow mode −50% em duração; frames > 50 ms −30% |
| Validação | A/B ao vivo dirigindo; `card_clock_line`; slots atrasados | A/B de processo; linha E1; calor de spill |
| Regressão | Pop-in de 1–2 frames | Thrash, P99 |
| Positivo → | Promover; G1 confere se resta spill (→ PR-01B) | Promover a prioridade; o árbitro só depois de A03 |
| Negativo → | PR-01B | Uma captura Nsight do início do slow mode; seguir para o PR-02 |

## PR-02 — Maior bloco serial

| Campo | PR-02A: esperas (A04) | PR-02B: prova local (A05) |
|---|---|---|
| Gatilho | `waiting for flights` + settle ≥ 5 ms | Refreshes ≥ 8 ms |
| Mudança | Atribuir os 3 maiores bloqueadores; estreitar uma classe de declaração de escrita com prova e modo `_CHECK` | Commit 1: P01 (snapshots mortos). Commit 2: P04 (prova por gap fora de `pending`) em sombra → ativo |
| Ganho buscado | Espera −50%; frame −2 a −4 ms | Refreshes −2 a −3 ms |
| Validação | Pares de processo; `_CHECK` com 0 avisos; upcheck | Sombra 30 min com 0 divergência; ABAB |
| Regressão | Imagem (dados obsoletos) | Bytes obsoletos; custo da prova maior que o fallback |
| Positivo → | Próxima classe; G1 | C1 em sombra (PR-05) |
| Negativo → | PR-02B | Rebaixar A06 no G2 |

## PR-03 — Perfil de build
- Commit 1: `lto = "thin"`. Commit 2 (separado): `lto = "fat"`, `codegen-units = 1`.
- Ganho buscado: `preparing` −3 a −6%; frame −1,5 ms ou mais em B1.
- Validação: CI + testes em release com LTO; ABAB BM-1 e BM-2; tempo de build registrado.
- Regressão: teste que falha só com LTO; build lento demais.
- Positivo → manter; PGO no G2. Negativo → reverter.

## PR-04 — Pipelines ou flicker
- **A08**, se o Z0 mostrou ≥ 1 evento/min: Z1 → Z2 → Z3 (doc 06 §3). Meta: 0 Create/tradução e 0 draws descartados por PSO numa rota conhecida depois do preload. Regressão a observar: commit e tempo de loading.
- **A03**, senão: isolar qual mecanismo provoca o flicker (`POOL_SMALL` por A/B ao vivo), corrigir a corrida e religar. Meta: 10 min de vegetação sem flicker; VRAM −0,8 GB ou mais.

## PR-05 — Segundo bloco serial e C1 em sombra
- Primeiro, o item restante de A04/A05.
- Depois, C1: resumo imutável por lista construído no Close (inclusive a inserção tardia de `VICTORY_COMING_AT_SUBMIT`), comparado em sombra com `copy_spans`, `refresh_front`, `declared_writes` e `joinable`.
- Aceitar: equivalência exata em 30 min; custo nas threads de lista menor que a economia no submit.
- Positivo → C1 ativo (PR-07 prepara C2). Negativo → A06 fica restrito a P04.

## O que se espera ter depois das cinco (intermediário, doc 08)

| Cena | Hoje | Depois das cinco |
|---|---|---|
| Dirigindo | 8–11 fps | 16–17 fps |
| Parado / andando (B0) | 18 fps | 19 fps (a GPU limita) |
| Cena pesada (B1) | 13,3 fps | ~15 fps |
| Lows a pé | Picos de 120–190 ms | Meta: 1% ≥ 13 fps |
