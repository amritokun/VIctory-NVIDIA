# 01 — Consolidação crítica dos estudos

Lidos: `docs/r8` (A01–A03), `docs/r8-a04-graphics-engineering` (11), `docs/r8-liberty-study` (10), `docs/r9-opus` (14), `docs/r10-draw-call-audit` (14), `docs/r11-pipeline-precompilation` (9), `docs/r12-gpu-offloading` (7), `docs/r16-capture-replay` (9), `docs/research` (`resource-retention.md` e `rtx4070-30fps/`, 13). Como controles também foram lidos `findings-rtx4070.md`, `findings.md`, `replay.md`, `bug-journal.md`, `troubleshooting.md` e o código citado.

## 1. O que cada estudo realmente acrescenta

| Estudo | Contribuição que sobrevive | O que não sobrevive ou está superestimado |
|---|---|---|
| **Relatório RTX 4070** | Os dados brutos: C ≈ G, os 85–89% de refreshes sem cópia, a forma do slow mode, a COPY dedicada dobrando os passes, a V2 regredindo e a lista de becos sem saída | O "teto do título de ~24 fps" assume que os 41 ms são execução, mas WFI fica em 45–50%. "Uploads em blocos inteiros de 64 KiB" é contradito pelo `send::take` atual. O commit medido não foi registrado. |
| **R0–R7** (`research/rtx4070-30fps`) | O mapa de arquitetura, a ordem de hipóteses do slow mode (contenção de fila em 1º, spill em 2º), o protocolo E0–E7, as regras de dívida esparsa com token enviado | É genérico, sem decisão: termina em "meça tudo" (R0). |
| **R8-A01** (HeyListen, ReLink) | Invariantes de autoridade (nunca esperar fence não enviada, decidir rota antes do trabalho granular), trim com histerese (`mirror_trim`) | Hash na captura (TICK-048/060) é técnica de replay Vulkan e não se aplica. O readback adiado deu resultado nulo em outro lugar. |
| **R8-A02** (TotK, Liberty, Pro Max) | A distinção entre paralelismo existente e efetivo (a lane `behind` troca o executor, não o período) e o plano por lista construído na gravação | A meta de "preparação < 30 ms" isolada da GPU. Tratou LTO como nota de rodapé. |
| **R8-A03** (NativeXRenderer etc.) | Não existe um passe inteiro descartável; o consumidor deve ler a versão de host antes de materializar | Memos de descritor/constante que já existem. Nenhuma estimativa. |
| **R8-A04** (VKD3D, DXIL-SPIRV, shadPS4, DXVK) | Pular o patch de EI quando assinatura e bytes coincidem; prova formal de metade para wave64 | Prioriza wave64 e mesh, onde o histórico deu ganho nulo (212 barreiras necessárias; 86% do mesh em espera). |
| **Liberty** | Resumo ordenado por segmento | Os números do Android (32 → 17 ms) não se transferem. |
| **R9 (Opus)** | A melhor síntese: o modelo `T ≈ max(C,G)+B`, a regra de que ganho de um lado só vale com o outro, a lição da V2 transformada em C2 com rota por shadow, os riscos e o prompt de V1 (E1–E4 implementados) | **(1)** Leu a evidência da 4070 SUPER como alavanca ainda disponível; ela já está nos defaults. **(2)** Levels on demand como ganho de 2,2–3,0 GB, sem saber que ele está desligado por flicker. **(3)** A baseline de 55 ms (B1 é 75 ms). **(4)** O modelo de bolha B é heurístico. **(5)** O M0-R exigia Nsight; o replay já faz a discriminação de colocação mais barato. **(6)** E4 entregue sem a prioridade de residência. |
| **R10** | O contador DRAWN auditado, a regra correta de que ganho interno ≠ frame, P01–P12 com anchors exatos, a explicação do overlay | O ranking é por simplicidade de prova, não por impacto. P01 tem economia quase certa e provavelmente invisível. "~13 fps até medir" é prudente, mas não decide nada. |
| **R11** | Os três modos de falha independentes (variante, descrição efetiva, objeto pronto antes do uso), as marcas de warm não verificadas, a invalidação excessiva de L1 por insumos globais, a sequência de instrumentação | O ranking 1 (coalescer miss L1) provavelmente é raro: `Shader` já memoiza. Nenhuma ligação com a cena B1, onde `making == 0`. |
| **R12** | Mostra, com contas honestas, que offloading rende 0–2 ms e que prova CPU e eliminação valem mais que migrar trabalho | O "Fill de CBV" (#1) não é offloading: é a família de esperas de dependência (A04 aqui) e já está ligado pelo launcher (`CARD_STEPS=2`). |
| **R16** | O inventário do replay host e os limites honestos (outras filas, streaming, CPU fora da cobertura) | "Precede o roadmap": o usuário já decidiu adiar. O replay host cobre a GPU, que é o que se valida offline. |

## 2. Propostas duplicadas (uma família, um ID)

| Família ASTRA | Nomes nos estudos |
|---|---|
| **A05/A06 — custo de provar que nada mudou** | R1 (R0–R7), A01.3, A02.1 (parte), R8.1, C1, C2 (R9), P01–P06 (R10), R12 #2, A04 #10 (parte) |
| **A04 — esperas artificiais de dependência** | `GPU_RO_SKIP` (já feito), R12 #1 (Fill CBV), A03.1 (duas pernas), R3 (R0–R7), `card_steps` estágios, settle da 5070 Ti |
| **A12 — helpers GPU** | H1 (R9), A04 #2/#5/#6, A03.3/A03.4, P12 (R10), R12 #4/#5 |
| **A13 — upload** | U1 (R9), R2 (R0–R7), A01.4, A03.2, A04 #1, R12 #3, §11 ReBAR |
| **A02/A14 — residência e VRAM** | V1 (R9), R6 (R0–R7), A01.6 (`mirror_trim`), E2–E4 |
| **A01 — contenção de cópia no slow mode** | Hipótese 1 do R0–R7/06, braço D do M0-R (R9), X10 (R9), relatório §5.6/§6 |
| **A07 — compilador** | C0 (R9), P11 (R10), A02.7, Liberty follow-up |
| **A08–A11 — pipelines** | R11 #1–#5, A03.7, R0–R7 R7 (parte) |
| **A15 — submissão em dois estágios** | C3 (R9), A02 "commit ordenado", 5070 Ti "one lever left" |
| **A16/A17 — shaders** | S1/S2 (R9), R5, A04 #3/#4/#7/#8 |

## 3. Conflitos entre propostas

1. **E2 (levels on demand automático) × launcher (levels desligado por flicker).** Hoje, ligar o árbitro religa um defeito visual. É preciso resolver o flicker (A03) antes de usar a VRAM que levels on demand libera.
2. **A13 GPU_UPLOAD × A02/A14 orçamento de VRAM.** Os dois consomem a mesma folga. GPU_UPLOAD também custa CPU (3 → 8–9 ms medido). Só depois de A02.
3. **A06 (C2) × A05 (P04).** Os dois mudam a mesma decisão de refresh. P04 é o passo local; C2 o substitui. Fazer P04 primeiro e só investir em C2 se P04 mostrar cobertura. Não somar ganhos.
4. **A15 (C3) × A06.** C3 antes de C1/C2 congela uma estrutura que C2 vai mudar. C3 por último.
5. **A16 (corrigir recusas) × qualquer medição de GPU.** Aumenta o trabalho da GPU e invalida o cache L1 (fingerprint do tradutor). Agrupar com outras mudanças de tradutor e fazer preload depois.
6. **A09 (limitar workers) × A08 (prontidão).** Menos workers atrasa a prontidão. A09 só limita trabalho *especulativo*, nunca o pedido por um draw.
7. **A01 (conter a COPY de texturas) × visual.** `UPLOAD_AHEAD` existe para evitar slots pretos ou cinza por um frame. Desligá-lo troca slow mode por pop-in. Por isso A01 é controle de admissão, não desligamento.

## 4. Provado × hipótese

**Provado (medição local identificada):**
- Remover dependência falsa de escrita move FPS quando o submit limita: 3080, +16% (`findings.md`).
- Uma fila COPY concorrente deixou todo passe ~2× mais lento e o slow mode permanente (relatório §5.6).
- Colocação em VRAM decidiu 3 → 21–25 fps na 4070 SUPER, **antes** dos defaults atuais.
- Cortar só CPU com a GPU no limite não move FPS (relatório §3).
- Reduzir resolução não move o frame (4070, 5070 Ti Laptop).
- V2 por página: 45 → 120–135 ms de preparação.
- Estreitar barreiras do título, filas paralelas do título e ExecuteIndirect mais barato: nulos.
- `POOL_SMALL`: RTX 2060, 10 → 13 fps e −800 MB (outro hardware, desligado por flicker).
- `CARD_AWAKE`: 19,0 → 17,4 fps (4070 Ti SUPER), por isso desligado.

**Hipótese (sem medição no HEAD):**
- Que a cadeia CPU serial limite B1 (o indício é o ~12 ms de DIRECT ociosa).
- A causa do slow mode (contenção da COPY de texturas × spill × outra).
- Quanto do G é execução real do título.
- Quanto resta de spill quente fora da VRAM.
- Que a compilação de pipelines contribua para o stutter dirigindo.
- Que os 68 descartes/frame sejam em boa parte o construtor de RT desligado e o `LEAVE_OUT` (o código mostra que esses caminhos incrementam `DROPPED`).

## 5. Economia interna × economia de frame

Todo número de economia neste roadmap é **interno** (ms do subsistema) até ser medido no frame. A conversão segue `ΔT = max(C,G) − max(C−ΔC, G−ΔG)`. Consequências:

- Com a GPU no limite, ganho só de CPU vale 0 fps (provado).
- Em B1, a DIRECT ociosa ~12 ms indica que o lado CPU/dependência está no caminho crítico **pelo menos parte do tempo**. Ainda assim, só o replay (G puro) diz quanto de ganho de CPU chega ao frame antes de a GPU passar a limitar.
- No slow mode a GPU limita sozinha: só intervenções de GPU e barramento contam ali.
