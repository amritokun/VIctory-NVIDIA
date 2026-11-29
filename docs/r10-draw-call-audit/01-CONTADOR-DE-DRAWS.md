# Contador de draws

`Host` lê o total monotônico `draw::drawn()` em `frame` e divide o delta pelo número de presents da janela de pelo menos um segundo. A barra formata com zero casas. O painel usa a mesma origem com sua própria janela. São médias de produção de comandos durante janelas de apresentação, sujeitas à defasagem entre gravação, execução e present.

| Categoria | Incremento de DRAWN | Como investigar quantidade |
|---|---|---|
| DrawInstanced | +1 após emissão, `draw.rs:6127` | Listagem de operações host em diagnostics, contar `draw` |
| DrawIndexedInstanced | +1 após emissão, `draw.rs:6311` | Listagem de operações host, contar `indexed` |
| DispatchMesh direto | +1 após cast e emissão, `draw.rs:5450` | Listagem `mesh`; `DispatchMeshX` direto converge na mesma rotina |
| ExecuteIndirect gráfico | +1 por chamada aceita dos tipos DRAW, INDEXED ou MESH em `draw.rs:6867`; conta mesmo quando joined | Trilha da chamada console e operações indiretas host, DRED `ran_indirect` registra kind e max sob diagnóstico |
| Registros efetivos de ExecuteIndirect | Sem incremento individual; zero, um ou vários por chamada | `max` é teto. Apurar contagem consumida após clamp e eventual merge no ponto de consumo, incluindo predicação e argumentos sem trabalho. O agregado atual é insuficiente |
| Dispatch direto ou indireto de compute | Sem DRAWN; caminhos aceitos usam DISPATCHED, com ressalvas para substituições e retornos antecipados | `draw::dispatched`, listagem de operações e medidores por pipeline |
| Draws e dispatches auxiliares | Chamadas diretas de helpers ficam fora dos quatro incrementos | Timestamps por categoria em `cardmeter.rs` e captura de fila com atribuição de origem; tempo por categoria sozinho é insuficiente para contar |
| Trabalho introduzido pela tradução | Retângulos podem duplicar vértices no mesmo DrawInstanced ou expandir geometria no shader; isso mantém +1. Helpers separados ficam fora | Inspecionar argumentos de IA e medidores/trilha de helpers; wave64 e GS ampliam trabalho dentro da operação |
| Descartes | Sem DRAWN; canais DROPPED, indiretos e slots têm coberturas diferentes | Ver [08](08-DRAWS-DESCARTADOS.md) |
| Repetições | Cada gravação aceita soma; reexecução da mesma gravação sem regravar pode executar de novo sem incremento | `thin::repeat` compara sequências, e correlação de identidade/geração de lista com submit revela reexecução |
| Gravados sem execução | Já contados; reset, lista nunca enviada, predicação e contagem zero podem mudar trabalho real | Correlacionar Close/Reset, ExecuteCommandLists e execução efetiva; agregado atual não deduz diferença |
| DLSS e apresentação | Fora de DRAWN | `cardmeter`, trilhas Streamline, composição e present, com contagem host por captura quando necessário |

A origem é híbrida em semântica: comandos de origem do título filtrados pela aceitação na ponte e contados no momento da gravação. A unidade é uma operação do tradutor, não uma primitiva, grupo, instância, chamada host após batching ou draw medido no silício. Há amplificação em comandos host por preparação, barreiras, clamps, cópias e helpers como profundidade twin/composição. O merging de indiretos também permite redução de chamadas host. Nenhum desses mecanismos prova que a cena tem draws demais.

[Coleta de janela](../../crates/victory-gpu/src/host.rs#L13806) · [Único contador e atomics](../../crates/victory-gpu/src/draw.rs#L820) · [Contagem indireta](../../crates/victory-gpu/src/draw.rs#L6860) · [Wrapper indireto](../../crates/victory-gpu/src/list.rs#L2799) · [Diagnóstico DRED](../../crates/victory-gpu/src/host/indirects.rs#L52)
