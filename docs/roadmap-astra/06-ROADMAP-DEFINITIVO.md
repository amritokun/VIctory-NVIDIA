# 06 — Roadmap definitivo (Ranking C: ordem de execução)

## 1. Princípio de ordenação

A ordem segue os gargalos **medidos no momento**, não os rankings A e B. Três fatos mandam:

1. **O slow mode é o maior custo isolado e é um problema de estabilidade.** Ele vem primeiro, desde que exista no HEAD.
2. **Em regime normal, a cadeia CPU serial é a candidata mais provável a gargalo em B1.** A DIRECT fica ociosa ~12 ms/frame, ou seja, a GPU passa fome. Ganho de CPU só vale até a GPU limitar, e o replay diz onde fica esse ponto.
3. **Pipelines, flicker e débito de correção são estabilidade.** Cada um entra quando a medição mostrar que está no caminho, não por calendário.

O único passo sem código é o **G0**. Ele é barato (uma sessão de rig) e tem poder de decisão alto: quatro números reordenam o plano inteiro. Não é "medir tudo": cada medição tem uma decisão escrita antes.

## 2. Sequência com gates

```
G0  Baseline pareada + 4 discriminadores ............................ (sem código; o usuário roda)
 │
 ├─ PR-01  ESTABILIDADE #1  Slow mode
 │          G0-c positivo (o slow mode segue UPLOAD_AHEAD) → A01 admissão da COPY de texturas
 │          G0-c negativo, slow mode presente             → A02 residência sob pressão
 │          slow mode ausente no HEAD                     → pular; o PR-01 passa a ser A08
 │
 ├─ PR-02  FPS #1  O maior bloco serial que o G0 medir no submit
 │          waiting for flights + settle ≥ 5 ms   → A04 (esperas de dependência)
 │          senão, refreshes ≥ 8 ms                → A05 (prova local: P04, com P01 no mesmo PR)
 │          G replay ≥ 0,9 × frame (GPU-crítico)   → pular para A12/A14 pelo teto do replay
 │
 ├─ PR-03  FPS (trilha paralela)  A07 perfil de build — ThinLTO primeiro
 │
G1  Reavaliar: novo C, G (replay), slow mode, eventos de PSO
 │
 ├─ PR-04  ESTABILIDADE #2
 │          Z0 ≥ 1 evento/min em gameplay → A08 (prontidão de pipelines: Z2 e Z3)
 │          senão                          → A03 (causa do flicker de folhagem)
 │
 ├─ PR-05  FPS #2  O outro de A04/A05; depois a fundação de A06 (C1 resumo por lista, em sombra)
 │
G2  Reavaliar: o CPU ainda limita? Qual é o teto de GPU no replay?
 │
 ├─ PR-06  ESTABILIDADE  O item restante entre A08 e A03; A09 se o Z0 mostrou disputa
 ├─ PR-07  FPS  A06-C2 (refresh por evento) em sombra → ativação por cobertura
 ├─ PR-08  FPS/GPU  A12 helpers (se o teto do replay passar de 2 ms) ou A14 (se `--buffers vram` passar de 3 ms)
 ├─ PR-09  CORREÇÃO  A16 recusas wave64 + revisão do LEAVE_OUT (com preload em seguida)
 ├─ PR-10  FPS  A13 upload
 │
G3  Reavaliar a meta: o que limita agora (GPU do título? barramento? submit serial?)
 │
 ├─ PR-11  A11 invalidação seletiva (antes do próximo ciclo de mudanças no tradutor)
 ├─ PR-12  A15 submissão em dois estágios (só se o CPU serial ainda limitar com A06 ativo)
 └─ PR-13  A17 wave64/mesh (só com tempo ativo comprovado no replay)
```

Cada PR fica atrás de um switch `VICTORY_*` lido por `toggled!`/`asked_for!`, desligado até ser aceito. A promoção a padrão é um commit separado.

## 3. Pipelines: frente especial

### Veredito sobre a hipótese do usuário

Os dados contradizem a hipótese de que a compilação explica a perda de FPS **em regime**:

- na cena B1, de 75 ms, `making == 0`: não havia PSO compilando;
- o slow mode é um fenômeno da GPU (todo passe fica mais lento na fila DIRECT); compilação na CPU não deixa passes da GPU mais lentos.

Os dados **sustentam** a hipótese para três efeitos ao dirigir e ao entrar no mundo:

1. **objetos faltando:** uma PSO gráfica não pronta faz o draw ser descartado (`make.rs:597-604`);
2. **stalls longos:** um compute espera até a PSO ficar pronta (um caso de 4,4 s registrado);
3. **disputa de CPU:** 10 workers mais as threads de compilação do driver contra 8 núcleos físicos.

Ou seja: **pipelines são primeiro um problema de estabilidade e de lows, e só secundariamente de FPS médio.** Isso coloca a frente no PR-04, com o Z0 já medido no G0. Se o Z0 mostrar eventos frequentes dirigindo, ela sobe para o PR-01 no lugar de A01.

### Sequência incremental até "zero compilação desnecessária em gameplay"

| Etapa | Conteúdo | Gate de entrada | Gate de saída |
|---|---|---|---|
| **Z0** (no G0) | Contar em gameplay, com logs que já existem: `draws dropped for pipelines not made yet`, `making`, `waiting()`, `LEFT_OUT`, HITS/MISSES de L1, linhas de load/build lento | — | Eventos por minuto, rota conhecida × nova, com cache aquecido e preload feito |
| **Z1** | Telemetria correlacionada por chave e frame em `shader_cache::cached`, `library::pipeline`, `make::ready`: miss real, espera de fila/lock, Load × Create, primeira demanda pronta ou não (R11, primeira PR) | Z0 ≥ 1 evento/min, mas sem atribuição | A causa dominante identificada |
| **Z2** | Warm honesto: marcar *done* só depois de um **Load aceito** em verificação fora de gameplay; reconciliar marcas depois de compactação ou rejeição (`fill_library`, `keep_library`, `library::save`) | Z1 mostra Create em PSO que tinha marca | 0 Create em PSO marcada |
| **Z3** | Prontidão de entrada no mundo: ordenar o prefetch pelo histórico de primeira demanda e registrar quantas chaves faltam no fim do loading (sem bloquear ainda) | Z1 mostra misses no início do mundo | ≥ 99% das primeiras demandas encontram o objeto pronto |
| **Z4** (= A09) | Limitar o trabalho **especulativo** a N workers durante o gameplay | Z1 mostra workers ativos no streaming + submit crítico | Frame de streaming −1 ms, sem mais descartes |
| **Z5** (= A10) | Coalescer miss duplicado por chave exata | Z1 mostra duplicatas > 5% | 0 traduções duplicadas |
| **Z6** (= A11) | Invalidação seletiva de L1 | Antes do próximo ciclo de mudanças no tradutor | Um update sem mudança de tradutor preserva 100% dos hits |
| **Z7** | Gate bloqueante no loading, quando houver sinal confiável do título | Z3 estável | 0 espera de PSO no primeiro minuto de gameplay |

**Memória:** a biblioteca L3 mapeada já teve working set de GB e um blob de 4,78 GB. Z3 e Z7 pré-materializam objetos. Medir o commit pela linha E1 em cada etapa e limitar por orçamento: num PC de 32 GB com ~45 GB de commit, prontidão total não pode custar paginação.

## 4. Capture & Replay: o papel no roadmap

O replay host existente (`victory replay`, telemetria do `6603bd00`) é **a ferramenta de validação GPU**:

| Uso | Comando-base | Decisão que habilita |
|---|---|---|
| G puro da cena B1 | `victory replay <cap> --loops 21` | Regime CPU × GPU (L-1) |
| Teto de colocação (A14) | `--compare --buffers vram` (e `--only-buffers min=<n>`) | Começar A14 ou não |
| Teto dos helpers (A12) | `--compare --skip-clamps`, `--skip-hash-passes`, `--batch-clamps` | Começar A12 ou não |
| Shaders (A16/A17) | `--shaders <pasta>` / `--shaders-b`, `--retranslate` | Imagem e tempo de variantes de DXIL |
| Regressão gráfica | Comparação de imagem do relatório; `--diverge` | Aceitação de qualquer PR de GPU |
| Memória | Snapshots de RAM/VRAM/pagefile do relatório | Pressão de A14 |

**Limites que obrigam validar no jogo:** CPU de preparação e de gravação (o replay parte de comandos já traduzidos), a fila COPY de texturas ("resources of other queues' work" não são gravados), streaming e slow mode, recursos reservados (tiles: A03), PSO e tradução em tempo real, pacing. O **R16 completo fica adiado**: ele só passa a valer quando um PR de CPU precisar de A/B reprodutível sem o jogo e o `VICTORY_AB` ao vivo não bastar.

## 5. GPU offloading

Fica fora do roadmap ativo. O R12 mostra, com contas honestas, 0–2 ms de serviço CPU transferível, e o item mais forte dele (Fill de CBV) é da família de esperas de dependência (A04), já ligado no launcher como `CARD_STEPS=2`. Reabrir só se o G2 mostrar a CPU limitando, com A04–A06 esgotados, **e** o replay mostrar folga de GPU ≥ 10 ms.

## 6. Gates de reavaliação

| Gate | Pergunta | Mudanças possíveis de ordem |
|---|---|---|
| G0 | Regime, slow mode, maior bloco do submit, eventos de PSO, link, perfil | Escolhe o ramo de PR-01, PR-02 e PR-04 |
| G1 | O PR-01 eliminou o slow mode? Para onde foi o gargalo depois do PR-02/03? | Se a GPU passou a limitar: A12/A14 antes de A06 |
| G2 | O CPU ainda é crítico? A cobertura de P04 justifica C2? | Se P04 cobriu < 30%: A06 só com C1; reavaliar A15 |
| G3 | O que separa o frame da meta? | Decide se 25–30 fps têm caminho ou se o teto é estrutural (doc 08) |

## 7. Regras que valem para todos os PRs

- O G0 vale como baseline enquanto o perfil, o driver, o link e o commit-base não mudarem. Toda mudança de covariável exige nova medição de controle.
- Um PR por fator. Os ganhos são medidos de forma incremental sobre a baseline acumulada dos PRs aceitos.
- Contagem de draws, dispatches, descartes e programas recusados igual entre os braços (sem ganho falso por omissão).
- Nenhum artefato do título no repositório (`docs/asset-policy.md`).
