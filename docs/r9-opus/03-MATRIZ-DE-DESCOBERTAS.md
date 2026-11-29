# 03 — Matriz de descobertas e cruzamentos

Classes de evidência: **L** = medição local registrada no repositório (relatório, findings ou comentário de código com run identificado); **C** = código do HEAD; **E** = citação de projeto externo pelos pesquisadores (não reverificada); **I** = inferência minha.

## 1. Matriz consolidada

| ID | Descoberta | Origem | Evid. | Âncora no VIctory | Classe | Vai para |
|---|---|---|---|---|---|---|
| D01 | Na classe 12 GB, cópias fora da VRAM tornam passes de compute 100–200× mais lentos (42 → 0,19 ms) | Comentário em `shadow.rs:284-292`, 4070 SUPER | **L** | `default_card_limits_mb` | **Implementar** | V1 |
| D02 | Janelas no card: 3 → 21–25 fps na 4070 SUPER | `shadow.rs:651-656` | **L** | `default_window_card_mb` | **Implementar** | V1 |
| D03 | Levels on demand economizaria 2,2–3,0 GB de VRAM, mas o modo automático exige orçamento ≤ 8 GiB e exclui a 4070 | `tiles.rs:46-51,79-92`, auditoria de memória unificada §5.1 | **C+L** | `tiles::wanted` | **Implementar** (com validação de imagem) | V1 |
| D04 | Prioridade de residência evita um degrau de "+40% de frame que não volta" | `host.rs:494-505` | **L** (rig não identificado) | `residency_high` | **Implementar** | V1 |
| D05 | Fila COPY dedicada deixou todo passe ~2× mais lento e o slow mode permanente | Relatório §5.6, §6 | **L** | `host/upq.rs` | Evidência para H-BUS | M0/V1 |
| D06 | Slow mode: todo passe 1,7–2×, enquanto dirige, potência 75 → 95 W, VRAM a 98% do orçamento | Relatório §6 | **L** | `texture/ahead.rs` (fila COPY de texturas) | **Investigar → V1** | M0 |
| D07 | Link Gen3 **x8** (deveria ser x16) | Relatório §1 | **L** | Hardware | **Pré-condição** | V0 |
| D08 | Resolução menor não muda o frame (4070, 5070 Ti Laptop) | Relatório §10, findings | **L** | — | Evidência: GPU não limitada por pixel | M0 |
| D09 | 85–89% dos refreshes não copiam nada; refreshes = 14–19 ms | Relatório §4, findings 5090 D | **L** | `host.rs:12661`, `shadow.rs:6234` | **Adaptar** | C2 |
| D10 | A prova lock-free por época já existe; o fallback é **em bloco** quando qualquer `pending` intersecta a faixa | Código | **C** | `shadow.rs:6252-6256`, `watch.rs:292` | **Adaptar** | C2 |
| D11 | Cada submissão percorre seus steps 5–6 vezes | Auditoria de memória unificada §4.3.5 | **C** | `host.rs` Batch | **Implementar** | C1 |
| D12 | O release não tem LTO e usa codegen-units padrão | `Cargo.toml:72-73` | **C** | — | **Implementar** | C0 |
| D13 | Uploads de 26–28 MB, 4,8–5,5 ms de GPU pelo link | Relatório §5.6 | **L** | `host/send.rs` | **Adaptar** | U1 |
| D14 | `SEND_BAR`: GPU 5,4 → 0,4 ms, CPU 3 → 8–9 ms | `host/send.rs:190-205` | **L** | `on_card()` | Base para classificação | U1 |
| D15 | Memória não vigiada é copiada inteira a cada refresh | Código | **C** | `shadow.rs:6385-6395` | **Investigar** (contar) | U1/C2 |
| D16 | Três passagens sobre bytes sujos (título → lado CPU → send own → GPU) | Código | **C** | `host/send.rs:1-20` | **Adaptar** (fundir) | U1 |
| D17 | Helpers 8,6–9,8 ms; compare 548 → 96 dispatches já em lote | Relatório §5.6 | **L** | `host/card_steps.rs`, `host.rs` card_before | **Implementar** (próxima etapa) | H1 |
| D18 | Clamps de EI causam ~74 trocas graphics↔compute por frame (≥ 4,4 µs cada) | Relatório §5.5-5.6 | **L** | `indirect.rs:387`, `indirect/batch.rs` | **Adaptar** | H1 |
| D19 | Patch de EI dispensável quando assinatura e bytes coincidem | A04 (VKD3D) | **E+C** | `indirect/merge.rs` | **Implementar** | H1 |
| D20 | ~95% das barreiras do título são reais; tradução completa custou ~8 fps | Relatório §5.4 | **L** | `list.rs:3269` | **Rejeitado** (estreitar barreiras do título) | doc 12 |
| D21 | 4 (até 24) programas wave64 sem lowering: o trabalho é descartado | Relatório §5.7, findings | **L+C** | `emit/mod.rs:659` | **Implementar (correção)** | S1 |
| D22 | 212 barreiras wave64 necessárias; otimizações conservadoras sem delta | Relatório §5.7 | **L** | `emit/lds.rs`, `fold.rs` | **Investigar** | S2 |
| D23 | 86% do peso de mesh está em passes "em espera" | Relatório §5.3 | **L** (não certificado) | — | Diagnóstico | M0 |
| D24 | Lock da fila de texturas: 226–277 ms de espera a cada 5 s em 4K | findings 5090 D | **L** | `descriptor/host.rs` `TextureQueue` | **Implementar** | T1 |
| D25 | Segundo estágio de submissão é o item que pode levar o preparing "de 21 a 10 ms" | Auditoria de memória unificada §4.3.6 | **C+I** | `host.rs:8649` | **Implementar** (último) | C3 |
| D26 | Autoridade por página (V2) regrediu de 45 para 120–135 ms | Relatório §7 | **L** | Ausente no HEAD | **Rejeitado** na forma original | doc 12 |
| D27 | Lazy copy-back: nulo (1,7–2× o custo eager) | PR 3118 (auditoria §3.3) | **E** | — | **Rejeitado** como primeira etapa | doc 12 |
| D28 | Na RTX 5080, a GPU fica ociosa 8–9 ms atrás do thread de submissão (Series X, 28 ms) | findings | **L** | — | Escala: GPU "do título" < 24 ms numa placa ~1,7× mais rápida | doc 06 |
| D29 | Sem `Evict`, sem `SetVideoMemoryReservation`; residência gerida só pelo VidMM | Código | **C** | `host.rs` | **Adaptar** | V1 |
| D30 | Contagem por sub-recurso: o título toca 2,5–5,5% das páginas que shaders escrevem; os leitores da ponte tocam 30–44% | Auditoria de memória unificada §3.3 (2583) | **E** | `copy_mapped` | **Investigar** | fora das ondas |

## 2. Cruzamentos entre os estudos (seção 6 do prompt)

Cada combinação foi avaliada contra o HEAD. Veredito: **Faz sentido**, **Faz sentido depois** ou **Não faz sentido agora**.

| X | Combinação | Veredito | Razão |
|---|---|---|---|
| X1 | Autoridade por intervalos (A01) + metadados de acesso do tradutor (A04/Liberty) | **Faz sentido depois** | Os metadados do tradutor limitam **o que um consumidor pode ler**, não o que está sujo. A interseção só reduz trabalho se o gargalo for "faixa lida grande demais" (root CBV de 64 KiB conservador). Isso não está medido. Pré-requisito: C1 (o resumo por lista é onde o footprint seria aplicado) |
| X2 | Upload diferencial (A01/A03) + GPU_UPLOAD + classificação | **Faz sentido** (U1) | O próprio HEAD tem o dado que decide: GPU_UPLOAD custa CPU (3 → 8–9 ms) e economiza GPU (5,4 → 0,4 ms). Só compensa quando a GPU é o limitador **e** os bytes já são mínimos. Logo: primeiro reduzir bytes (diff fundido), depois colocar por classe |
| X3 | Captura de comandos + deduplicação de estado (A02/A03) | **Não faz sentido agora** | Afeta as threads de lista, que não estão no caminho crítico serial |
| X4 | Planejamento paralelo + publicação ordenada (A02) | **Faz sentido** (C1 → C3) | O resumo por lista é construído em paralelo no Close (C1). O commit ordenado só revalida épocas (C3). Essa é a única forma de tirar trabalho do lock sem repetir o erro da lane assíncrona |
| X5 | Cache de descritores + épocas de coerência (A03/A04) | **Faz sentido depois** | A época do heap já existe. Ganho em threads de lista |
| X6 | Otimização de shaders + eliminação de barreiras artificiais (A04) | **Faz sentido** apenas para barreiras **nossas** (helpers, clamp) | As barreiras do título são reais (D20) |
| X7 | Agrupar auxiliares + menos trocas Graphics/Compute (A03/A04) | **Faz sentido** (H1) | O clamp é a principal fonte de trocas. Agrupar clamps cujos produtores estão em **submissões anteriores** (já executadas, cuja fence o card ordena por ser fila única) numa única fase no início da lista elimina trocas sem prova intra-lista. Produtor na mesma lista → caminho atual |
| X8 | Readbacks seletivos + vida útil dos recursos (A01) | **Não faz sentido agora** | O relay já está fora do caminho crítico (RTX 5080: 1–2 ms de espera). É ganho em núcleos ociosos, não em frame |
| **X9 (novo)** | Residência (A01 `mirror_trim`) + levels on demand (HEAD) + colocação por calor (traffic, HEAD) | **Faz sentido, primeiro** (V1) | É a combinação que **ninguém** propôs. Libera VRAM artificial (níveis sem dados) e a reinveste em cópias e janelas lidas pela GPU a cada frame, com prioridade de residência e histerese. Ataca o tempo de GPU "do título" e o slow mode |
| **X10 (novo)** | Fila COPY de texturas + leituras de shader pelo PCIe (H-BUS) | **Faz sentido investigar primeiro** (M0) | Se os passes leem dados pelo barramento, o streaming na fila COPY divide o link e dobra o tempo de **todo** passe. Esse é exatamente o sintoma do slow mode e do experimento da fila COPY de uploads |
| **X11 (novo)** | Resumo por lista (C1) + refresh orientado a sujeira (C2) | **Faz sentido** | O resumo marca "esta submissão lê o shadow S na faixa F" sem walk. A sujeira chega por evento. O flush visita **só** a interseção, não os ~10.000 pedidos |
| **X12 (novo)** | Diff no refresh + send own (D16) | **Faz sentido** (U1) | Escrever os runs alterados direto na memória da submissão no mesmo laço do `changed_runs` elimina uma passagem de CPU sobre os bytes sujos |

## 3. Soluções que eliminam categorias inteiras de trabalho

1. **Leituras de shader pelo PCIe** (V1): eliminadas para todo dado que for lido a cada frame e couber na VRAM liberada. Categoria hoje invisível nas métricas: aparece como tempo "do título".
2. **Verificação por pedido** (C1 + C2): o trabalho passa de O(pedidos de refresh) para O(faixas sujas ∩ faixas lidas).
3. **Uma passagem de CPU sobre bytes sujos** (U1/X12).
4. **Trocas de subcanal do clamp** (H1/X7), para produtores já submetidos.
5. **Re-walks de steps** (C1).

Nenhuma delas elimina trabalho do título. Todas eliminam trabalho que existe só por causa da ponte.
