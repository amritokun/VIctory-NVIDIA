# R11 — Previsão de ganhos e medição

Nenhuma série local foi produzida neste estudo. Os comentários do HEAD registram casos em RTX 3060 em que loads tardios de PSOs early coincidiram com 3–15 FPS por 30–45 s, e casos de builds lentos com samplers estáticos. Isso orienta hipóteses, sem isolar causalidade ou prever o ganho atual. A biblioteca mapeada também tem exemplos de working set na ordem de gigabytes e referência a blob de 4,78 GB. São observações históricas de configurações específicas. [Prefetch](../../crates/victory-gpu/src/pipeline/make.rs#L779) · [Memória e I/O](../../crates/victory-gpu/src/pipeline/library.rs#L26) · [Save](../../crates/victory-gpu/src/pipeline/library.rs#L991)

| Fonte de stutter | Como atribuir no A/B local |
| --- | --- |
| Tradução RDNA2 → DXIL | Cronometrar função emit, fila/limite de tradutores, leitura/decode L1 e escrita L1 separadamente. Registrar chave, variante, thread, resultado, bytes e coalescência. |
| Criação da PSO e driver | Medir root/normalização, entrada/saída de Load e Create, HRESULT e tempo de CPU por thread. `MAKE_US` no caminho da biblioteca começa antes do lookup, e o Create sem biblioteca segue outro retorno. Use ETW com amostragem e eventos disponíveis para estimar trabalho do driver. Se o compilador interno não for observável, publicar apenas custo agregado da API e diferença controlada entre cache implícito frio e quente. |
| Carregamento | Medir abertura/validação, hard faults/map, leitura/decode de receitas e L1, lock por nome e chamada de Load. Use logs de slow load existentes como ponto de partida. |
| Escrita | Separar book, L1, StorePipeline, Serialize, substituição e duração de espera por lock. Correlacionar I/O, tempo de CPU, pressão e fila de submissão durante os saves. |
| Contenção | Medir tempo executando e runnable de workers e thread de submissão, prioridade, fila, CPUs disponíveis e períodos de GPU ociosa. Com todas as etapas e qualidade iguais, variar concorrência e momento de trabalho. Compilação concorrente pode tirar throughput real quando submissão está no caminho crítico, ainda que nenhum draw espere explicitamente. |
| RAM e VRAM | Acompanhar private commit, working set, hard faults e budgets local/não local. Medir picos por fase e sob escrita. Volume da biblioteca e quantidade de PSOs não estimam VRAM diretamente. |
| Misses e recusas | Contar chaves e eventos, incluindo variante nova, chave/driver incompatível, entrada ausente/evictada, falha de persistência, atraso no prefetch e falha repetida. Correlacionar `ready/wait` por frame. Separar retries temporários de falhas determinísticas. |

[Contadores L1](../../crates/victory-gpu/src/queue.rs#L1308) · [Tempos L3](../../crates/victory-gpu/src/pipeline/library.rs#L819) · [Espera](../../crates/victory-gpu/src/pipeline/make.rs#L995)

## Protocolo para validação pelo usuário

- Fixar build do título, save/rota, opções efetivas, clocks/perfil, GPU, driver, runtime, resolução e sequência de cenas. Registrar estado inicial de cada cache e distinção entre cache de arquivo quente e compatibilidade de blobs. Manter frame generation fora da métrica de FPS real e preservar carga visual, draws e dispatches.
- Comparar em sessões repetidas e ordem alternada, com caches equivalentes dentro de cada braço. Isolar L1 quente de L3 frio, depois L3 pronto em disco de PSO residente antes da demanda. Medir também rota já conhecida, rota inédita e reabertura após atualização não gráfica. O estado do cache opaco NVIDIA deve ser controlado quando possível e declarado quando não for observável.
- Separar preparação, menus/loading, começo do mundo e gameplay estável. Publicar tempo até entrada, FPS real por frames/tempo, P99/P99,9 de frametime, 1%/0,1% lows com convenção explícita (por exemplo, inverso da média da cauda) e duração/frequência de frames fora do orçamento. Usar amostra longa para cauda de 0,1%. Relatar tempo de espera bloqueante e tempo em que a GPU ficou sem submissão.
- Para atribuir causalidade, usar interseção temporal e cadeia de dependência até o frame. Somar intervalos de espera sem dupla contagem e evitar somar tempo de workers concorrentes como se fosse tempo de frame. Comparar custo deslocado a loading com custo removido integralmente.

O limite otimista de ganho médio em uma janela é `T / (T - C) - 1`, sob número fixo de frames completos e remoção de `C` segundos exclusivamente do caminho crítico. `C` é desconhecido. Se L1/L3 e residentes já estiverem quentes, a média sustentada pode ficar igual. Benefício tende a aparecer no primeiro uso e nos lows quando existem stalls evitáveis. Sem traço causal também não há percentual defensável para P99,9 ou redução de stutter.
