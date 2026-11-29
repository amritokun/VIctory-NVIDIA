# 04 — Arquitetura-alvo

## 1. O maior problema arquitetural

São dois defeitos, ambos de **direção**, não de eficiência local:

1. **A coerência é guiada pelo consumidor e verificada no thread serial.** Cada uso (pedido de refresh por faixa lida por draw) pergunta "mudou?" no `Host::submit`. Por isso o custo escala com *draws × bindings* (≈ 8 µs/draw no 5700X, doc 01) e não com *bytes alterados*: 85–89% das perguntas respondem "não". As otimizações anteriores (época lock-free, ask_once, sift paralelo) baratearam a pergunta, mas não a eliminaram.
2. **A colocação é decidida por frações fixas do orçamento, sem medir quem a GPU lê.** Numa placa de 12 GB, isso deixa dados lidos a cada frame na RAM do PC, atravessando um link Gen3 **x8**. A evidência local mostra 100–200× de diferença por passe (`shadow.rs:284-292`). O tempo que isso custa aparece como tempo "do título".

O segundo é **o maior problema de desempenho para este hardware**, porque atinge o lado que limita (GPU) e explica o slow mode. O primeiro é **o maior problema estrutural**, porque fixa o teto de CPU.

## 2. Hipótese unificadora H-BUS (a verificar em M0)

> No rig da 4070, uma fração material do tempo de GPU atribuído ao título é leitura de shader pelo PCIe de recursos fora da VRAM. O link é compartilhado com uploads e com o streaming de texturas na fila COPY. Quando o streaming aumenta (dirigindo), a banda disponível aos passes cai pela metade e **todo** passe fica ~2× mais lento.

| Observação histórica | Explicada por H-BUS? |
|---|---|
| Todo passe 1,7–2× mais lento, mesma lista de passes (§6) | Sim: contenção de um recurso compartilhado por todos os passes |
| Ocorre dirigindo, some ao parar (§6) | Sim: o streaming de texturas pela fila COPY de texturas (`texture/ahead.rs`) |
| Fila COPY de uploads → todo passe 2×, slow mode permanente (§5.6) | Sim: o mesmo mecanismo, permanente |
| Resolução menor não muda nada (§10; 5070 Ti) | Sim: o tempo não é de pixel |
| SM throughput ~8%, WFI 45–50% (§5.2) | Compatível: passes esperando memória remota drenam devagar |
| VRAM a 98% do orçamento, 3,5–6,3 GB não locais (§8) | Compatível, **mas** o número mistura lados CPU intencionais com spill |
| Potência sobe de 75 para 95 W no slow mode | **Parcialmente contra**: espera pura de PCIe baixaria a potência; a atividade do copy engine e do controlador de memória pode subir. É um ponto fraco a esclarecer |
| 4070 SUPER: 3 fps → 21–25 fps ao pôr cópias e janelas no card | Sim, diretamente |

**O que invalidaria H-BUS:** um GPU Trace (Nsight) mostrando vazão de leitura PCIe pela GPU < ~1 GB/s durante os passes do título no modo normal **e** sem aumento no slow mode. Ou o slow mode persistir com `VICTORY_UPLOAD_AHEAD=0`, fila COPY de texturas ociosa e link x16.

## 3. Subsistemas: atual → incremental → externo → redesenho → eliminação

| Subsistema | Atual | Otimização incremental | Técnica externa adaptada | Redesenho | Eliminação possível | Decisão |
|---|---|---|---|---|---|---|
| **Colocação/VRAM** | Frações fixas; levels on demand só ≤ 8 GiB; sem prioridade | Subir limites, ligar RESIDENCY_HIGH | `mirror_trim` com histerese e benefício mínimo (ReLink) | **Árbitro único de VRAM** por classe, com calor medido e histerese (V1) | VRAM de níveis sem dados; staging duplicado | **Redesenhar (V1)** |
| **Refresh/coerência** | Pull por pedido, prova por página e época, fallback em bloco | Prova por gap fora de `pending` | Buffer cache "CPU-modified regions" (shadPS4); dirty bits (DXVK) | **Invalidação por evento + conjunto de uso por submissão** (C2) | ~90% das verificações | **Redesenhar (C2)**, sem camada nova sobre a antiga |
| **Planejamento da submissão** | 5–6 walks no thread serial | Fundir walks | Plano por lista (Liberty, TotK) | **Resumo imutável por lista no Close** (C1) | Re-walks | **Implementar (C1)** |
| **Publicação** | 1 thread, lock da preparação ao envio | — | Gravador/encoder separado (Android, Metal) | **Dois estágios**: preparar N+1 enquanto N é enviado (C3) | Parte do tempo serial | **Último** (alto risco) |
| **Upload** | 3 passagens; WC em RAM; SEND_BAR desligado | Diff fundido no send | Placement por classe (A01/A04) | Classe CPU-escreve/GPU-lê-uma-vez → GPU_UPLOAD **quando a GPU limita** | 1 passagem de CPU | **Adaptar (U1)** |
| **Helpers GPU** | Compare/hash/prefetch em lote; clamp por lote de EI | Agrupar mais | First-consumer batching (VKD3D) | Fase única de clamps de produtores já submetidos; pular patch idêntico | Trocas de subcanal, dispatches | **Adaptar (H1)** |
| **Barreiras do título** | Mapeamento conservador | — | Enhanced barriers | — | Nenhuma (95% reais) | **Manter** |
| **Filas** | 1 DIRECT + COPY de texturas | — | Async compute | — | — | **Manter DIRECT. Rever a COPY de texturas à luz de H-BUS** |
| **Wave64** | Split/folded/LDS exato; 4–24 recusas | — | Prova de metade (A04) | — | — | **Corrigir recusas (S1), depois S2** |
| **Readback** | Relay ansioso fora do caminho crítico | — | Dívida esparsa (A01) | — | — | **Manter** |
| **Gravação de listas** | Thin, 8 threads | Lock da fila de texturas | — | — | — | **T1** |
| **Pipelines** | Cache + library + warm | — | — | — | — | **Manter** (caudas) |
| **Present** | Clock livre | — | — | Present no clock (auditoria §4.4) | — | Depois de 30 fps na média |

## 4. Coerência redesenhada (C2) sem repetir o erro da V2

O erro da V2 foi **classificar por página antes do caminho antigo e manter o caminho antigo vivo**: compare/hash/prefetch, laço por página do relay e bordas continuavam a executar. O custo passou a ser *novo + velho*, com cobertura de 0,05–0,44%.

Regras de desenho que impedem a repetição:

1. **Decisão por shadow, uma vez, antes de qualquer trabalho granular.** Cada `Shadow` tem `route ∈ {Legacy, Evented}`, fixado na criação e só rebaixado (Evented → Legacy, nunca o contrário) por um evento conhecido: alias desconhecido, remap, memória não vigiada. Um shadow Legacy segue **exatamente** o caminho de hoje, a custo idêntico.
2. **Um shadow Evented nunca entra em `Batch::refreshes`.** O caminho antigo não é chamado para ele. Não há dupla reconciliação por construção.
3. **A sujeira é empurrada, não perguntada:**
   - Fontes de escrita CPU: o resultado do write watch da submissão (`ask_once`), as faltas de guard (`publish`), as escritas explícitas de I/O (`kernel_writing`, DirectStorage) e as cópias do título executadas por nós. Todas já passam por `journal_mut().note(page, …)` (`watch.rs`).
   - Nesse ponto único, as páginas notadas são mapeadas por um **índice de intervalos** (backing → shadows Evented) e acrescentadas ao `dirty: IntervalSet` de cada shadow afetado.
   - Custo: O(páginas escritas × shadows por página).
4. **O uso é marcado na gravação, não no submit:** o resumo da lista (C1) já carrega `(shadow, faixa)` para cada leitura. No submit, para cada shadow Evented usado, `dirty ∩ faixas_usadas` → `update_free` só nessas faixas → remove da sujeira. Faixa usada e limpa custa **zero**.
5. **Escritas de shader pendentes** (`pending`): continuam excluídas como hoje (gap por gap). A diferença é que só se visita o gap **sujo**, não cada gap pedido.
6. **Aliases:** só entram em Evented os backings cuja lista de views é conhecida por `xmem` (identidade backing + offset + geração). Uma nova view sobre o backing marca todos os shadows afetados como sujos por inteiro (conservador) e reavalia a rota.
7. **Medir antes de ativar:** fase em sombra, em que o caminho Evented calcula o que faria e o Legacy faz o trabalho. Compara-se, por submissão, o conjunto de bytes copiados. Qualquer divergência de bytes bloqueia a promoção.

**Critério de cobertura (aprende com a V2):** só vale ativar se, na fase em sombra, ≥ 70% dos **pedidos** de refresh caírem em shadows Evented **e** o custo do índice de intervalos + marcação ficar < 25% do custo atual dos refreshes desses shadows. Abaixo disso, C2 é abandonado, e o que se mantém é só a prova por gap (D10).

## 5. Árbitro de VRAM (V1)

```
             ┌──────────── orçamento DXGI local (QueryVideoMemoryInfo, já em host.rs:15438) ───────────┐
             │  reserva: render targets + DLSS + margem de streaming do título (histerese ±256 MiB)    │
             │                                                                                          │
classes ───► │  T0 texturas do título     T1 níveis mapeados (levels on demand: só níveis com dados)    │
             │  B1 cópias de buffer       W1 janelas         I1 internos da ponte (hash, scratch, ahead)│
             └──────────────────────────────────────────────────────────────────────────────────────────┘
                 ▲ calor: bytes lidos pela GPU por frame por 64 KiB (vinculado/ligado × usos), medido em
                 │ toda submissão a partir do resumo de leitura (C1) ou, antes de C1, por draw (traffic)
```

- **Libera:** níveis sem dados (levels on demand por pressão, não por orçamento ≤ 8 GiB); a reserva dos 4.096 × 64 KiB "buffers made ahead" no card, que nunca são devolvidos (auditoria §6); peças frias.
- **Reinveste:** sobe os tetos de `card_limits`/`window_card_most` **por calor**: a cópia ou janela mais lida fora da VRAM é promovida primeiro, até a reserva.
- **Protege:** `SetResidencyPriority(MAXIMUM)` para B1/W1/I1 quentes e render targets; NORMAL para texturas. Isso garante que, sob pressão, o VidMM rebaixe texturas antes de dados lidos por todo passe.
- **Histerese:** promoção e rebaixamento com benefício mínimo e espera crescente após oscilação (o método do `mirror_trim`). Nunca realocar um recurso com writes pendentes ou referenciado por flight; a identidade fica até a fence.
- **Não altera bytes nem semântica:** é só colocação. O risco de correção fica concentrado em levels on demand (que já tem teste no card, `tiles.rs`), tratado no doc 11.

## 6. Invariantes preservados

Ordem de publicação por fila; fence só depois do envio; nenhuma espera sob lock que o completador precise; o último escritor CPU ganha sobre a cópia GPU fora de faixas declaradas; nenhum trabalho do título omitido; equivalência de shader exata (fallback genérico).
