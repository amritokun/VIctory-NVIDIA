# Relatório final R9: para revisão arquitetural independente

**Escopo.** VIctory-NVIDIA, branch `docs/rtx4070-findings`, HEAD `6ce37af5d22b090f006e9b1a52ed343b9c6a5365`. Meta: 33,33 ms por frame em cena pesada na Ryzen 7 5700X + RTX 4070 12 GB + 32 GB + B450, sem frame generation, sem reduzir a carga e sem perder correção.

**Método.** Leitura integral de:

- o relatório da 4070;
- a auditoria R0–R7 (12 arquivos);
- os estudos R8-A01, A02, A03 e A04, mais o Liberty;
- `docs/findings.md` (cinco rigs);
- `docs/unified-memory-audit.md`;
- o código do HEAD nos caminhos de submissão, refresh, write watch, send, colocação, tiles, residência, filas, clamps e recusas wave64.

Nada foi compilado, executado ou alterado. A base é **exclusivamente este repositório**: logs fora dele foram descartados. Os repositórios externos não foram reverificados e as afirmações sobre eles são citações dos pesquisadores.

**Limitações que o revisor deve pesar.**

1. Não há nova baseline: todos os números partem da baseline histórica.
2. O relatório da 4070 não registra o commit medido. Correções posteriores, como `GPU_RO_SKIP`, podem ter mudado C.
3. O "tempo do título" de ~41 ms mistura execução, dreno e, segundo a tese deste relatório, leitura pelo barramento.

---

## 1. Diagnóstico

Baseline histórica B0: frame ≈ 55 ms (18 fps), C (thread de submissão) ≈ 45 ms, G (fila DIRECT ocupada) ≈ 48 ms, bolha ≈ 6 ms. Dirigindo, 8–11 fps ("slow mode": todo passe 1,7–2× mais lento).

O período segue T ≈ max(C, G) + B. Com C ≈ G, **nenhuma intervenção isolada passa de ~+1 fps** no modo normal. O relatório já provou isso para a CPU.

**Tese central (H-BUS).** Uma fração material de G é leitura de shader pelo PCIe Gen3 **x8** de dados que a ponte deixou fora da VRAM, e o mesmo link é dividido com uploads e com o streaming de texturas na fila COPY. As evidências locais:

- RTX 4070 SUPER (classe 12 GB), registrada no código: com 5,7 GB de cópias na RAM, passes de compute levavam 42/32/27 ms; com as cópias no card, 0,19/0,25/0,41 ms. O jogo foi de 3 para 21–25 fps (`shadow.rs:284-292`, `:651-656`).
- A fila COPY dedicada deixou **todo** passe 2× mais lento e o slow mode permanente (relatório §5.6).
- O slow mode aparece com streaming (dirigindo) e não muda com resolução (relatório §6, §10).
- Na 4070, VRAM a 98% do orçamento, link x8 e levels on demand **desligado por política** (modo automático só ≤ 8 GiB, `tiles.rs:79-92`), apesar de a própria contabilidade estimar 2,2–3,0 GB economizáveis.
- `SetResidencyPriority` só existe atrás de um switch desligado. Um comentário de run registra um degrau de +40% no frame com cara de dado quente rebaixado (`host.rs:494-505`).

O ponto fraco da tese: a potência **sobe** no slow mode (75 → 95 W), o que espera pura de PCIe não explica sozinha. **Os quatro estudos e a R0–R7 não usaram essa evidência.**

**Defeito estrutural de CPU.** A coerência é "pull": cada pedido de refresh por faixa lida pergunta "mudou?" no thread serial. São ≈ 8 µs/draw no 5700X e ≈ 5,6 no 9800X3D, e 85–89% das perguntas dão "não". A prova já é lock-free por época (`watch.rs:292`). O que custa é o volume de perguntas, o fallback em bloco quando qualquer escrita de shader pendente intersecta a faixa (`shadow.rs:6252`) e os 5–6 walks por submissão.

## 2. Auditoria dos estudos (resumo; detalhes no doc 02)

| | Implementar | Adaptar | Investigar | Já implementado | Redundante | Rejeitado |
|---|---|---|---|---|---|---|
| A01 | — | placement por classe; trim com histerese (→ V1) | dívida esparsa; occlusion | prova por época; cache de texturas; chunks de 4 MB | writeback por vetor | hash na captura |
| A02 | plano por lista (C1); LTO/PGO (C0) | memo de binding | footprint de constantes | backpressure; reciclagem | — | gravação intra-lista |
| A03 | — | duas pernas; clamps; escopo de sync (→ H1) | especialização; operação nativa | diff por bytes; memo; PSO | constantes | — |
| A04 | helpers por primeiro consumidor; pular patch de EI (→ H1) | upload por região (→ U1); máscaras de binding | wave64 (S2); footprints; mesh; AS | — | — | — |

As recusas wave64 são **correção, não desempenho**: o trabalho é descartado. Consertá-las (S1) **aumenta** G, e toda medição atual tem carga abaixo da do console.

## 3. Arquitetura-alvo (doc 04)

- **V1, árbitro de VRAM.** Livro-razão por classe, calor por cópia (bytes lidos pela GPU por frame), política pura com reserva, histerese e espera crescente; tetos dinâmicos de admissão; levels on demand por pressão (12 GiB); prioridade de residência por classe. Só colocação, sem mudar bytes.
- **C1 + C2, coerência por evento.**
  - Rota decidida **uma vez** por shadow (Legacy/Evented), e um shadow Evented **nunca** entra no caminho antigo.
  - A sujeira é empurrada do ponto único `Journal::note` por um índice de intervalos.
  - O uso é marcado no resumo da lista (C1).
  - O flush visita só sujo ∩ usado.
  - Fase em sombra com diff de bytes.
  - Critério de cobertura ≥ 70%; abaixo disso, abandonar e manter só a prova por gap.

  Isso evita o erro da V2 (classificar sobre o legado).
- **C3:** dois estágios de submissão, por último.
- **U1:** diff fundido no send; GPU_UPLOAD por classe só quando a GPU limitar.
- **H1:** fase única de clamps de produtores de submissões anteriores; patch de EI só quando a assinatura diferir.
- **Preservar:** a fila DIRECT única, as barreiras do título, o relay ansioso e o fallback exato do wave64.

## 4. Previsões (provisórias; docs 05–06)

Ganhos prováveis por intervenção, internos ao subsistema:

| Lado | Intervenção | Ganho provável |
|---|---|---|
| G | V1 | −3 a −7 ms |
| G | U1 | −1 a −2 ms |
| G | H1 | −1 a −2 ms |
| G | S2 | −0,5 a −1,5 ms |
| G | S1 (débito) | +0,1 a +1,5 ms |
| C | C0 | −1,5 a −3 ms |
| C | C1 | −2 a −4 ms |
| C | C2 | −5 a −8 ms |
| C | C3 | −3 a −5 ms |
| C | U1 | −1 a −2 ms |
| Hardware | V0 (x16) | G −2 a −4 ms |

| Cenário | C | G | B | Frame | FPS | Dirigindo |
|---|---:|---:|---:|---:|---|---|
| Pessimista | 42,5 | 47,5 | 6 | 53,5 | **18–19** | 8–11 |
| **Provável** | 31 | 39,5 | 2,5 | 42 | **≈ 24 (22–26)** | 13–17 |
| Otimista | 26 | 28,5 | 4 | 32,5 | **≈ 31 (29–32)** | ≈ normal |

Por onda (provável): onda 0 → 18; onda 1 (V1, C0, C1, S1) → 21; onda 2 (C2, U1, H1, S2) → 23; onda 3 (C3, T1) → 24; onda 4, condicional à atribuição da cadeia do título, → 26–28.

**Para 33,33 ms é preciso, simultaneamente:** G ≤ 30 (−18), C ≤ 29 (−16; ≤ 5,5 µs/draw), B ≤ 4, slow mode ≤ +3 ms e S1 pago. Os tetos físicos: link x8 ≈ 165 MB/frame de todo o tráfego a 30 fps, e um thread serial de CPU. **Conclusão: 30 FPS é plausível, não provável. O cenário provável é ~24 fps.**

## 5. Decisão: o primeiro ataque (doc 08)

**M0-R, experimento de 1 a 2 dias, com o link conferido antes (V0).**

- Baseline no HEAD com os instrumentos existentes (linhas do host, timeline, divisão dos refreshes, `video_memory`, `CARD_REFUSED`, `tiles::STATS`) mais Nsight GPU Trace (vazão PCIe, SM ativo, engines) em normal e em slow mode.
- A/B com switches existentes: `VICTORY_LEVELS_ON_DEMAND=1`, `VICTORY_RESIDENCY_HIGH=1`, os tetos `VICTORY_CARD_BUFFERS_MB`/`VICTORY_CARD_WINDOWS_MB` e `VICTORY_UPLOAD_AHEAD=0` (diagnóstico).

Critérios fixados antes:

| Resultado | Primeira intervenção de código |
|---|---|
| Leitura PCIe ≥ 1,5 GB/s nos passes, **ou** G −3 ms, **ou** slow mode −30% | **V1** |
| H-BUS refutada com G > C | **H1** |
| G < C − 3 ms | **C1** |

**Por que V1 vem primeiro:**

- ataca o lado limitante no pior modo;
- tem a evidência mais forte (local e na mesma classe);
- é o menor risco de corrupção entre os candidatos de alto impacto (não muda bytes);
- é reversível por switch;
- é validável por contadores objetivos;
- desbloqueia as medições de GPU e o valor dos ganhos de CPU.

**Por que não as outras:**

- C2/C1/C0/C3: só CPU, 0 fps enquanto G > C;
- C2 e C3 têm alto risco;
- U1 e H1 são menores e dependem da folga de VRAM ou da atribuição;
- S1 é débito.

**Ganho esperado:** provável G −3 a −7 ms (≈ +1 fps isolado a pé, +4 a +8 fps dirigindo); pessimista 0; otimista G −10 a −14 ms.

**Próximo gargalo:** o thread de submissão; depois dele, a execução e espera do título na GPU.

O prompt completo de V1 está no doc 10. Ele traz:

- switch `VICTORY_VRAM_ARBITER`, desligado por padrão e idêntico ao comportamento atual quando desligado;
- política pura testável sem GPU;
- tetos por atomics fora do thread de submissão;
- sem migração de VA de cópias vivas nesta entrega;
- invariantes, erros e testes;
- critérios de sucesso e de regressão;
- rollback.

## 6. Riscos principais (doc 11)

| Intervenção | Risco principal |
|---|---|
| V1 | Pressão de VRAM e thrash; níveis atrasados (redução involuntária de qualidade, verificada por diferença de imagem em posições fixas) |
| C2 | Dados obsoletos, aliases |
| C3 | Deadlock e fence não submetida |
| H1 | Argumentos de EI obsoletos |
| S2 | Equivalência |
| C0 | UB latente exposto por LTO |

Ganho falso por omissão é controlado com contagens de draws, dispatches, bytes e **programas recusados** iguais entre braços. Os runs de correção são separados dos de desempenho, com ABAB ≥ 3 pares, mediana e P95.

## 7. Rejeitado (doc 12)

- V2 como projetada (substituída por C2);
- hash por chunk na captura;
- writeback diferencial;
- lazy copy-back;
- estreitar barreiras do título;
- filas do título em paralelo;
- fila COPY para uploads;
- GPU_UPLOAD global;
- zero-copy universal;
- hoisting local de clamps;
- otimizar código de mesh;
- reduzir resolução ou qualidade;
- frame generation;
- aproximações de shader;
- occlusion para cortar draws sem contrato provado.

## 8. Perguntas para o revisor independente

1. A potência crescente no slow mode é compatível com H-BUS? Proponho que sim, via atividade do copy engine e do controlador de memória, mas é o ponto mais fraco da tese.
2. O modelo de bolha B (6 / 4 / 2,5 ms) é razoável com uma única observação histórica?
3. A restrição "sem migração de VA" em V1 deixa ganho suficiente, já que só a admissão muda?
4. O critério de cobertura de 70% para C2 é conservador o bastante, dada a lição da V2?
5. A baseline da 4070 precede `GPU_RO_SKIP`? Se sim, a ordem de prioridade entre GPU e CPU fica ainda mais a favor da GPU.
