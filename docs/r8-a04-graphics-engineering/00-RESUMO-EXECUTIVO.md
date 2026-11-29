# R8-A04 — Engenharia gráfica para 30 FPS reais

A primeira decisão de engenharia é separar o custo dos **produtores no caminho crítico** do tempo atribuído aos seus consumidores. Na RTX 4070, o relatório atribui ~19,8 ms a mesh, mas classifica ~86% desse peso em pipelines associados a espera. O tempo ativo ainda não foi isolado. Os candidatos com lastro mais direto são trabalho de coerência criado pelo VIctory, uploads e compute wave64 exato. Os casos de baixa ocupação e forte espera podem exigir intervenções diferentes mesmo quando aparecem sob a mesma PSO.

| Referência histórica | Leitura para a nova baseline |
|---|---|
| Preparação CPU 45–56 ms e GPU ~48 ms | Medir tempo de preparação, tempo de GPU e intervalo entre presents separadamente, com suas sobreposições. |
| Draws ~22 ms, compute ~19 ms, auxiliares 8,6–12 ms | Categorias de capturas diferentes ou sobrepostas. Não somar como orçamento. |
| Wave64 emulado ~8,6 ms | Medir somente contra referência de semântica exata e medir também efeitos nos consumidores. |
| Uploads ~4,8–5,5 ms em enlace histórico Gen3 x8 | Verificar largura efetiva do enlace, bytes e fração de caminho crítico antes de estimar retorno. |

O alvo é 33,33 ms por frame apresentado, sem geração de frames. Se os ~48 ms de GPU se repetirem numa medida comparável, o caminho de GPU precisará cair cerca de 14,7 ms. Uma redução isolada de tempo de GPU não basta quando a CPU ainda determina a cadência. Hardware de referência: Ryzen 7 5700X, RTX 4070 12 GB e 32 GB de RAM. A baseline nova está em preparação. [Relatório RTX 4070](../findings-rtx4070.md) · [Orçamento local](../research/rtx4070-30fps/09-ORCAMENTO-30FPS.md)

## Escopo e proveniência

| Projeto | Branch | HEAD auditado | Licença da fonte estudada |
|---|---|---|---|
| VIctory-NVIDIA | docs/rtx4070-findings | 6ce37af5d22b090f006e9b1a52ed343b9c6a5365 | GPL-3.0-or-later, Cargo.toml |
| VKD3D-Proton | master | 71cae091b06571e51446cf2a937f0b04c237c04d | LGPL 2.1, verificar cabeçalho por arquivo |
| DXIL-SPIRV | master | 4096eb8d2872922951ec7bf6ceca7a8e74032e19 | MIT para o compilador, componentes externos têm termos próprios |
| shadPS4 | main | a575ac2843da28a7e7cf2d066a5d79650a195a4c | GPL-2.0-or-later nos arquivos analisados |
| DXVK | master | 6ff50c08aa00a2ce877e8460333690b41d87203e | zlib/libpng |

Os clones superficiais ficaram em uma pasta temporária exclusiva fora do checkout. As propostas descrevem algoritmos para implementação Rust independente. Nenhum trecho externo ou artefato de título foi incluído. O cruzamento histórico usa o relatório da RTX 4070, arquitetura, notas wave64 e a pesquisa disponível em `docs/research/rtx4070-30fps/`. O [roadmap R0–R7](../research/rtx4070-30fps/10-ROADMAP-IMPLEMENTACAO.md) e os [experimentos E0–E7](../research/rtx4070-30fps/11-EXPERIMENTOS-VALIDACAO.md) foram lidos da árvore de trabalho. As faixas do roadmap são hipóteses de planejamento da baseline anterior.

## Roteiro de leitura

- [VKD3D-Proton](01-VKD3D-PROTON.md) · [DXIL-SPIRV](02-DXIL-SPIRV.md) · [shadPS4](03-SHADPS4.md) · [DXVK](04-DXVK.md)
- [Wave64 NVIDIA](05-WAVE64-NVIDIA.md) · [Custo dos mesh shaders](06-MESH-SHADERS.md) · [Otimizações do tradutor](07-OTIMIZACAO-TRADUTOR.md)
- [Dependências](08-DEPENDENCIAS-E-BARREIRAS.md) · [Cruzamento com o código](09-CRUZAMENTO-VICTORY.md) · [Dez propostas](10-PROPOSTAS-IMPLEMENTACAO.md)
