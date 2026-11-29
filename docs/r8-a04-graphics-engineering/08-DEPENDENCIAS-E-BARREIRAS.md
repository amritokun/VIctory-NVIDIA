# Dependências, escopos e trabalho auxiliar

O histórico atribui ~95% das barreiras do título a dependências reais e registra perda quando se traduziu a semântica completa com handoffs adicionais. Também concentra ~90% da GPU numa fila. Para essa baseline, o alvo testável é o trabalho criado pelo VIctory e o modo como ele interfere na cadeia existente. O VKD3D-Proton agrupa obrigações de clear/copy e distingue emitir um build de AS de sincronizar seu consumo; DXVK só consulta classes de readers quando existem writes potencialmente relevantes e usa dirty state. shadPS4 contabiliza CPU/GPU authority em arenas. [Histórico](../findings-rtx4070.md) · [VKD3D](01-VKD3D-PROTON.md) · [DXVK](04-DXVK.md) · [shadPS4](03-SHADPS4.md)

## Representação mínima

Identificar cada acesso por alocação e geração, intervalo ou subrecurso, tipo de acesso, estágio, fila, ticket e procedência título/interna. Views distintas podem referenciar os mesmos bytes. Um range que transborda, um heap dinâmico sem conjunto enumerável ou um shader sem footprint completo vira desconhecido. Guardar última escrita e leitores ainda pendentes para gerar RAW, WAR e WAW. Guardar separadamente layout/alias/discard, residência, ordenação de fila, visibilidade e obrigação de CPU readback. RAR dispensa serialização de memória quando o estado, layout e semântica explícita permitem. Em heap de título, memória mapeada e recursos tiled, endereço sozinho não identifica a geração física.

Usar `list.rs::pack_barrier_groups` como entrada para relações explícitas; `draw.rs::barstat_access` e os acessos usados por `card_steps::copied_reads` oferecem dados, com níveis diferentes de certeza. `card_steps::plan_with` é o candidato para agregar trabalho privado. Vincular cópia produzida e first use antes da fronteira de lista. Emissão manda tickets para `host.rs::submit` e relay. Acesso CPU que exige visibilidade força publicação e conclusão das operações relevantes. Revalidar uma previsão no momento correto de submissão com lista fechada e estado de fila conhecido.

O plano já existente em two_queues.rs calcula waits hipotéticos, mas grava as listas do título como DIRECT. Separar fila de compute exigiria decidir tipo da lista antes da gravação, cortar passes de twins que usam raster e resolver recursos com estados gráficos. Faixas disjuntas não autorizam duas filas a escrever simultaneamente no mesmo recurso D3D12. [Plano local de filas](../../crates/victory-gpu/src/host/two_queues.rs)

## Regras de transformação

- Unir syncs internos com scopes compatíveis quando não há acesso interveniente, mudança de alias/layout, query ou fence observável. Para enhanced barriers verificar feature, legalidade de tipo/fila e restrições de estabilidade do root binding. Usar o caminho existente quando há incerteza.
- Atrasar compare/hash/copy auxiliares até o primeiro observador, desde que a fonte tenha vida e versão congeladas e a decisão preserve o significado da espera e do readback. Coletar quantidade de handoffs evitados, bytes e GPU critical path.
- Forward de copy em `card_steps` requer igualdade de conteúdo e alcance, inclusive overlap parcial, sincronização entre filas e garantia de que writes intermediários não alteraram a fonte. Resolver planejamentos conflitantes em ordem de execução. Preservar side effects do título.
- Um ticket de copy queue só entrega sobreposição quando range, trânsito de ownership/layout, adapters e motores admitem independência. A/B deve computar custo do signal/wait, fila adicional, PCIe e VRAM. Manter fila direta quando o overhead domina ou o grafo fecha ciclo.
- Ao reutilizar fence wait, comparar identidade, geração do timeline, flag de compartilhamento e ordem por fila. Consolidar apenas waits com mesma obrigação já satisfeita antes do consumidor. Não confundir conclusão de uma fila com visibilidade em outra.

## Experimentos de falsificação

A/B por mecanismo, comparando logs compactos de ordens, contadores de bytes e imagens/buffers sintéticos. Casos: clear UAV seguido de leitura por mesh; count GPU; reads adjacentes com layout igual ou distinto; WAR sem escrita intermediária; alias de textura/buffer; overlapping copies; rebind não uniforme; allocator reusado; produtor submetido depois da gravação do consumidor; waits interfilas cruzados; CPU fault antes de submit; work-in-flight durante recycle. Validar caminho legado e enhanced quando aplicável. Depois comparar frame real completo sem exportar conteúdo do título.

[Especificação D3D12 Enhanced Barriers](https://microsoft.github.io/DirectX-Specs/d3d/D3D12EnhancedBarriers.html)
