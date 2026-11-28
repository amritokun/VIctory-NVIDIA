# Fase B — Card Compare

Data: 2026-11-28  
Branch: `experimental/v28-optimization`  
Recovery preservado: `f043982`  
Commit da otimização: `314ae7c`  
Identidade local: `KADxz_7 <kadxz7@users.noreply.github.com>`

## Auditoria

Foram investigados `host.rs`, `host/card_steps.rs`, `host/torn.rs`, `shadow.rs`, `copystat.rs`, `descriptor/host.rs`, `indirect.rs`, `indirect/batch.rs`, os módulos de replay e `tests/replay.rs`, incluindo cópias, residência, barreiras, fences, hash CPU e o shader interno `CARD_COMPARE`.

O Card Compare usa grupos de 64 threads, uma parte de hash por thread e uma redução serial. A redução em árvore foi descartada porque mudaria a ordem do hash e poderia alterar as flags de diferença.

## Alteração implementada

O commit `314ae7c` avaliou `[unroll]` no loop fixo de 64 elementos. A ordem das operações, seeds, loads, modos de comparação, barreiras e escritas em `hashes`/`differs` foi preservada. A validação B.1 não encontrou ganho robusto; o caminho default voltou a `[loop]`, mantendo `[unroll]` apenas como variante experimental do benchmark.

Foram adicionados testes determinísticos para dados inalterados, alteração parcial, alteração de um byte e escritas concorrentes observadas em landings.

## Batch Clamps e fallback

Na captura `capture-2093`, os 181 clamp passes não possuem consumidores agrupáveis reconhecidos pelo editor de replay: `181 -> 0`, `0 records`. Isso não significa que sejam clamps inúteis. As listas originais foram preservadas, com `0 original, 0 grouped, 0 preserved, 0 discarded` no contador específico. A causa é incompatibilidade entre a forma capturada e o formato de lote esperado: não há registros de consumidor/indirect argument buffer compatíveis no escopo aberto do lote.

O fallback transacional permanece obrigatório para lotes vazios ou parciais; nenhum comando foi removido para produzir ganho artificial. `VICTORY_CARD_REHASH_RUNS=1` também não agrupou passes dessa captura e foi rejeitado como otimização efetiva.

## Integridade e limitação

Os cenários válidos mantiveram PSNR de 40,5 dB e não relataram falhas ou descartes indevidos. `capture-2093` replaya pipelines/DXIL já gravados; o Card Compare foi sempre o DXIL capturado `1714c9f818619997`. Portanto a captura não recompila nem mede o `[unroll]` novo. O shader novo foi compilado e executado no WARP; medir seu custo exige uma nova captura/retradução que use o pipeline desta revisão.

`--skip-hash-passes` foi executado somente como diagnóstico e omitiu 666 dispatches; não é otimização válida. A Fase C não foi iniciada.
