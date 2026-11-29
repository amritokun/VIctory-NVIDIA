# 09 — Roadmap por ondas (no máximo 4 agentes simultâneos)

**Agentes fixos por domínio**, para que nenhum toque a estrutura crítica de outro:

- **A**: memória GPU e residência;
- **B**: submissão e coerência CPU;
- **C**: helpers GPU e upload;
- **D**: tradutor de shaders.

Toda intervenção entra atrás de um switch `VICTORY_*` lido por `toggled!`/`asked_for!` (`switch.rs`), **desligado por padrão** até ser aceita.

## Protocolo A/B comum a todas as ondas

1. A RAM precisa estar validada (relatório §9). Registrar a largura do link (V0). O driver é fixo.
2. Perfil fixo (Series S, DLSS performance, FG **desligado**), conferido no F1 em cada run. Segundo processo. Cache de shaders e pipelines aquecido (`victory warm --used`).
3. Cenas: (a) 2 min parado/a pé na cena pesada de referência; (b) trajeto dirigindo com início por tecla (`VICTORY_KEYS_FILE` se disponível).
4. **Pares alternados ABAB, no mínimo 3 pares.** Reportar mediana, P95 e P99 do frame, frames > 33,3 e > 50 ms, C, G e B (timeline), e frames únicos exibidos.
5. Ganho aceito só se a mediana melhora acima da dispersão entre pares **e** o P95 não piora.
6. Run de **correção** separado do run de desempenho: o diagnóstico profundo perturba o FPS.
7. Nada medido fica no repositório (`docs/asset-policy.md`). Só números agregados nos documentos.

---

## Onda 0: pré-condições (1–2 dias, 1 agente + desenvolvedor no rig)

| Item | Conteúdo |
|---|---|
| Objetivo quantitativo | Nova baseline com C, G e B e dispersão < 5% entre pares; decisão de H-BUS pelos critérios do doc 08 |
| Intervenções | V0 (link), M0-R (doc 08) |
| Responsável | A (análise) + desenvolvedor (hardware e runs) |
| Arquivos | Nenhum de código |
| Aceitação | Baseline documentada; decisão binária registrada |
| Abandono | Não se aplica (é medição). Se a RAM for instável, **parar tudo** |
| Reversão | — |
| Previsão | 18 fps (19 se x8 → x16 surtir efeito) |

## Onda 1: GPU memória + habilitadores CPU (2–3 semanas)

| Agente | Intervenção | Arquivos (regiões) |
|---|---|---|
| A | **V1**, árbitro de VRAM (se M0-R confirmar; senão A faz **H1** no lugar de C na onda 2) | `shadow.rs:255-700` (limites e admissão de cópias e janelas), `tiles.rs:74-110` (política), `host.rs:460-580` (residência), `host.rs:15430-15500` (`video_memory`), `resource.rs` (criação de texturas: classe e prioridade); **novo** `host/vram.rs` |
| B | **C1**, resumo por lista | `host.rs:12400-12800` (Batch), `list.rs` (Close), `list/thin.rs` (fim da gravação); **novo** `host/summary.rs` |
| C | **C0**, perfil de build | `Cargo.toml` `[profile.release]` (`:72`) e `[profile.diag]` |
| D | **S1**, recusas wave64 | `crates/victory-shader/src/emit/mod.rs:659-720`, `emit/lower/`, `fold.rs`, `emit/lds.rs` |

- **Conflitos:** A e B editam `host.rs` em regiões disjuntas. O merge de A vem primeiro, e B faz rebase. C não conflita. D fica em outro crate, mas a saída do tradutor muda: o fingerprint do cache (`translation_fingerprint`) muda e todos os caches de shader são invalidados (avisar o desenvolvedor). Cargo.lock não muda com C0.
- **Dependências:** V1 depende de M0-R. C1 e C0 não dependem de nada. S1 não tem dependência.
- **Objetivo quantitativo:** G −3 a −7 ms normal; slow mode −30% de duração; C −3 a −6 ms (C0 + C1). Débito S1 ≤ +1,5 ms G.
- **Aceitação:**
  - V1: G cai ≥ 3 ms ou o slow mode cai ≥ 30%; não-local "quente" (bytes lidos por frame fora da VRAM) cai ≥ 50%; nenhum quadro com nível de textura faltando em steady state (comparação de capturas na mesma posição); P95 sem piora; sem `DEVICE_REMOVED` em 30 min.
  - C1: equivalência exata, por submissão, entre os consumidores alimentados pelo resumo e pelos walks (teste em sombra); C cai ≥ 1,5 ms.
  - C0: suíte verde; C cai ≥ 1 ms.
  - S1: zero recusas nos programas listados; diferencial exato contra a referência por opcode.
- **Abandono:**
  - V1: sem queda de G e de slow mode depois de 2 iterações de política → V1 fica só como telemetria, e o agente A passa para H1.
  - C1: custo nas threads de lista > ganho no thread de submissão.
  - C0: qualquer teste falhando só com LTO (investigar UB; não promover).
- **Reversão:** um switch por intervenção, desligado por padrão. C0 reverte o `Cargo.toml`.
- **Previsão depois da integração:** C 40, G 43, B 4 → **≈ 21 fps** (18,5 / 23).

## Onda 2: CPU estrutural + GPU auxiliar (3–4 semanas)

| Agente | Intervenção | Arquivos (regiões) |
|---|---|---|
| B | **C2**, refresh por evento | `watch.rs` (`Journal::note` e chamadores; índice de intervalos), `shadow.rs:6150-6420` (refresh), `host.rs:12648-12800` (flush); **novo** `shadow/evented.rs` |
| C | **H1**, helpers e clamps | `indirect.rs:380-470`, `indirect/batch.rs`, `indirect/merge.rs`, `host/card_steps.rs`, `host.rs:8960-9050` (card_before/card_take) |
| A | **U1**, upload (parte 1: `send.rs` e classes de colocação; parte 2, o diff fundido, **só depois do merge de C2**) | `host/send.rs`; parte 2: `shadow.rs:6100-6180` (`copy_stale`) |
| D | **S2**, wave64 (só PSOs com tempo ativo comprovado no M0) | `victory-shader` |

- **Conflitos:**
  - B (C2) e A (U1 parte 2) editam `shadow.rs` → **sequencial**: C2 primeiro.
  - C (H1) e B (C2) editam `host.rs` em regiões disjuntas.
  - U1 parte 1 e H1 tocam o caminho do card. A interface (`card_take`) fica congelada durante a onda, com mudança só por acordo.
- **Dependências:** C2 ← C1 + divisão do custo dos refreshes (M0). U1 ← V1 (folga de VRAM). H1 ← M0. S2 ← S1.
- **Objetivo quantitativo:** C −6 a −9 ms; G −3 a −5 ms.
- **Aceitação:**
  - C2: na fase em sombra, ≥ 70% dos pedidos em shadows Evented, custo de índice e marcação < 25% do custo atual e **zero** divergência de bytes copiados por submissão em 30 min com alias, remap e I/O; depois de ativado, refreshes −5 ms.
  - H1: argumentos e contagens idênticos byte a byte (oráculo); trocas de subcanal −30%; G −1 ms.
  - U1: bytes no barramento −40%; G de upload −1 ms; C sem piora.
  - S2: diferencial exato; G −0,5 ms.
- **Abandono:**
  - C2: cobertura < 70% → manter só a prova por gap (D10) e remover o resto.
  - H1: o produtor não é provável antes da gravação para a maioria dos clamps.
  - U1: CPU de WC > economia de GPU.
  - S2: sem delta fora da captura profunda.
- **Reversão:** switches. C2 tem rebaixamento Evented → Legacy por shadow em tempo de execução, além do switch global.
- **Previsão depois da integração:** C 33, G 39,5, B 4 → **≈ 23 fps** (19,5 / 27).

## Onda 3: publicação + caudas (3–4 semanas)

| Agente | Intervenção | Arquivos |
|---|---|---|
| B | **C3**, segundo estágio (**sozinho** em `host.rs:8649-9282` e `queue/behind.rs`) | `host.rs` submit, `queue/behind.rs`, `shadow.rs` (`PREPARED`, `CARD_WORK`: só leitura e revisão) |
| C | **T1**, fila de texturas | `descriptor/host.rs` (`TextureQueue`) |
| A | Análise para a onda 4: cadeia produtor → mesh, com G pós-V1/H1 (sem código) | — |
| D | Disponível: correções que surgirem dos diferenciais de S1/S2 | `victory-shader` |

- **Objetivo:** C −3 a −5 ms; caudas: P99 sem piora.
- **Aceitação:**
  - C3: zero deadlock em 60 min com fault injection (fences atrasadas, `DEVICE_REMOVED` simulado, readback imediato, present síncrono); ordem de fences idêntica; C −3 ms.
  - T1: espera do lock −50%.
- **Abandono:** C3 com qualquer deadlock não explicado → reverter e documentar.
- **Previsão:** C 30, G 39,5, B 2,5 → **≈ 24 fps** (19,5 / 29–31).

## Onda 4 (condicional): atribuição do título

Só se a análise de A mostrar que os passes de mesh "em espera" esperam trabalho nosso. Previsão: 26–28 fps provável, 31–32 otimista. Sem essa evidência, **o plano termina perto de 24 fps** e a pergunta passa a ser de hardware (link, VRAM) ou de tradução de shaders do título (S2 ampliado).
