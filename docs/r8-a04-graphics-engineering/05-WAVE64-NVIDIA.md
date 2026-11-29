# Wave64 exata sobre warp32

O VIctory já tem seleção por `emit/mod.rs`, análise `wave_local`, convergência e `lds_order` em `lower/analysis.rs`, exchanges em `emit/lds.rs` e transformação folded em `fold.rs`. Revise a seleção real por pipeline na próxima baseline. O documento folded também registra caminhos históricos aproximados e recusados. A comparação de desempenho deve usar somente variantes exatas e registrar cobertura e motivo de fallback. [Wave64 folded](../wave64-folded.md)

## Prova para executar duas metades independentes

Particione lanes lógicas em L=[0,31] e H=[32,63], preservando IDs lógicos e mapeamento de grupos. Para cada região do CFG, relacione o estado de cada lane ao estado do interpretador wave64. Em entradas, os registros e memória devem coincidir. Em cada transição, os valores que podem chegar a efeitos observáveis precisam depender apenas do estado da mesma metade ou de estado comum demonstradamente idêntico. Inclua:

1. Proveniência das condições escalares e das máscaras EXEC/VCC. Um branch `EXEC==0` muda de escopo com a divisão. Provar que a decisão combinada preserva as transições observáveis, ou manter predicado global.
2. Índice do shuffle. Para todo índice definido e lane ativa receptora, o bit 5 do produtor deve coincidir com o bit 5 da receptora e a regra de fonte inativa deve ser preservada.
3. Usos das máscaras. Ballot como dados, eleição de primeiro ativo, scan, `mbcnt` e redução podem fazer a metade baixa influenciar a alta mesmo com ALU vetorial independente. Uma prova de bits usados pode eliminar uma palavra da máscara. A ausência de uso direto do high dword não basta se houver carry ou compare de 64 bits.
4. Saídas, iterações e efeitos. Verificar phis nas junções e backedges. Uma metade que termina antes pode alterar rendezvous, visibilidade LDS, ordem de atomics e participação. Barreiras de título continuam de grupo salvo prova independente da semântica inteira.
5. FP e helpers. FP reduction pode observar ordem, arredondamento, FTZ e NaN. Pixel quad, helper lanes e WQM precisam de domínios próprios. Identidade por metade inclui máscara de participação no instante da operação.

Indução sobre os passos do shader e equivalência nas junções dão a obrigação formal. Um teste diferencial procura contraexemplos e documenta cobertura. `lane_uniform` deve ser fortalecido com escopos explícitos de grupo, wave lógica e metade, bits conhecidos e informação de controle. Uma inferência desconhecida mantém a via exata genérica. O reconhecimento de shuffle do DXIL-SPIRV e a seleção de pontos de encontro do shadPS4 são as duas referências. [DXIL-SPIRV](02-DXIL-SPIRV.md) · [shadPS4](03-SHADPS4.md)

## Escolha por região

| Estratégia | Condição e custo |
|---|---|
| Shuffle nativo em warp | Fonte na mesma metade comprovada e lanes ativas compatíveis. Preservar ID lógico, inclusive em predicados derivados. |
| Duas palavras de máscara | Materializar lo/hi sob demanda, mantendo carry, comparação e liveness. Prefixo na metade alta soma popcount de lo se observado. |
| Duas warps com scratch | Operações distantes precisam de rendezvous com grupo participante, mapping verificável, scratch alinhado e fase comum. Evitar suposições sobre ordem de escalonamento das warps. |
| Folded | Cada lane host mantém valores de duas lanes lógicas e registra EXEC em dois planos. Usa shuffles host para cruzar planos. Pode elevar pressão de VGPRs e reduzir warps ativas. Confirmar guardas de efeito, LDS e ordem de operações. |
| Divisão seletiva de região | Legal quando a saída e o estado interno observável independem da metade oposta. A transição entre representações precisa preservar os participantes, fase de grupo e escopos. |

Agrupar exchanges independentes num mesmo ciclo de publicação → sincronização → consumo → proteção de reuso. Dar slots não sobrepostos a resultados ainda vivos. A proteção de reuso só pode desaparecer quando nenhum produtor pode sobrescrever antes do último leitor e nenhum outro efeito depende dessa barreira. Rotação de slots ou buffer duplo exige prova também entre iterações. Medir aumento de LDS e de vivos simultâneos. Em folded, preferir encurtar vida de pares e materializar somente o plano consumido, evitando especular loads/atomics do plano inativo. Reorganizar tamanho de grupo só com preservação de `GroupThreadID`, índices lineares, cobertura, memória compartilhada, número de workgroups e dimensões indiretas.

O VIctory já contempla coalescência de barreiras consecutivas em split-LDS e tem cobertura específica para leituras. O incremento proposto é planejar conjuntamente produtores e consumidores de múltiplos valores antes da emissão, com prova de fase e reuso. [Teste de paridade split-LDS](../../crates/victory-shader/src/emit/bitcode/opt.rs#L6194)

## Critério experimental

Casos sintéticos: máscaras zero, metade única, alternada e cheia; eleição com primeiro na metade alta; shuffles 31→32 e 32→31; grupos parciais e multidimensionais; loops divergentes com scratch reutilizado; LDS ao lado de atomics; OOB e wrap; leituras sob WQM onde aplicável. Comparar buffers, máscaras, contagens e efeitos com referência por opcode em wave64, WARP quando a semântica for suportada e hardware de wave64 para oráculo independente. Usar padrões determinísticos em memória compartilhada. Para concorrência válida com múltiplos resultados, comparar conjunto permitido e invariantes de contagem e ordem. Medir exchanges, barreiras, ciclos de espera, registradores/temporários, spills, warps ativas/elegíveis e caminho produtor→consumidor. Os ~8,6 ms históricos são exposição da categoria, sem estimativa de economia.
