# Otimização consolidada — Victory-NVIDIA-V28

Data: 2026-11-28  
Branch: `experimental/v28-optimization`  
Hardware prioritário: Ryzen 7 5700X, RTX 3060 12 GB, 24 GB DDR4-3200, NVMe, Windows 11.

## Escopo executado

Foram lidos `FASE-A-REPLAY.md`, `FASE-B-CARD-COMPARE.md`, `FASE-B1-BENCHMARK.md`, `HASH-OPTIMIZATION.md` e `COMPARATIVO-FASE-B.md`. Não existe `AGENTS.md` no repositório; as instruções externas de `C:\Users\rilld\.codex\RTK.md` foram seguidas.

As fases C, C.1, D, D.1, E, E.1, F, F.1 e G foram auditadas de acordo com o código existente. Foram executados os benchmarks D3D12 disponíveis, testes focados e builds. Nenhuma alteração de sistema, driver, Windows, jogo, DRM, save, cache existente ou captura foi feita.

## Fase A — Replay / clamps

Implementada anteriormente em `f043982`.

- Fallback transacional preserva clamps, comandos, argumentos, barreiras e dependências quando não há consumidores agrupáveis.
- Contadores impedem declarar como ganho um experimento com descarte.
- Em `capture-2093`, os 181 clamps não possuem consumidores indiretos compatíveis no escopo da lista; o resultado `181 -> 0 records` é fallback, não otimização.
- `Skip Hash Passes` permanece somente diagnóstico e não foi promovido.

## Fase B / B.1 — Card Compare e hash

Commits preservados: `314ae7c`, `5567623`, `387b7f8`, `38acb69`.

O benchmark D3D12 isolado compilou e executou PSOs distintos diretamente na RTX 3060, com GPU timestamps, aquecimento, alternância e 100 amostras por caso. O `[unroll]` produziu DXIL diferente, mas as medianas variaram apenas `-0,23%`, `-0,16%` e `-0,13%`, sem ganho reproduzível fora da margem. Os hashes foram iguais bit a bit. O caminho default permanece `[loop]`.

DXC/SM6.x não estava disponível. Wave32 não foi implementado porque a redução ordenada de 64 estados é parte da semântica do hash; uma árvore alteraria a ordem.

## Fase C / C.1 — ExecuteIndirect e clamps

O código já possui command signatures, scratch buffers, batching, budget, barreiras de UAV/transição e merge opcional de indiretos. A auditoria confirmou que `indirect::merge` só une execuções quando kind, pipeline, epoch, bindings, stride, buffer, offsets e ausência de count buffer são compatíveis.

Benchmark direto executado no adaptador `NVIDIA GeForce RTX 3060` (`indirect::bench::bench_indirect_draw_barriers`):

| Cenário | GPU mediana | CPU recording | Observação |
|---|---:|---:|---|
| 3200 draws, um por vez, main | 24,14 ms | 5,49 ms | baseline do harness |
| Janelas de 32, barreiras novas | 31,08 ms | 0,57 ms | reduz CPU, mas aumentou GPU neste caso |
| Janelas de 32, `this`/budget GPU | 1,07 ms | 0,52 ms | cenário sintético do harness |
| Um por vez, `card` | 20,85 ms | 4,64 ms | budget no card |
| Janelas de 32, `card` | 0,97 ms | 0,55 ms | cenário sintético do harness |

Esses números são ganhos sintéticos do harness; não foram promovidos como ganho no jogo porque a captura não contém consumidores compatíveis com Batch Clamps e não há validação de cena urbana. Nenhuma alteração adicional foi feita em C/C.1.

## Fase D / D.1 — Descritores, CPU e sincronização

A auditoria encontrou potenciais gargalos, mas nenhum candidato seguro o bastante para alteração autônoma:

- `memory::ready` usa um mutex global para manter consistência entre arenas, directory e landings; particioná-lo sem uma prova de ordenação pode expor memória incoerente.
- `descriptor::sync_heaps` mantém a estrutura de heaps protegida durante a varredura e agrega resultados por partes; reduzir o lock exige preservar slots dinâmicos e a ordem de publicação.
- `host/card_steps.rs` possui planejamento dependente de ranges, cópias e épocas; paralelização indiscriminada pode alterar dependências.
- As decisões de heap, root descriptors e refresh já têm fallback genérico e contadores de espera.

Testes focados aprovados: 12 testes de `descriptor`, 47 de `descriptor::host`, 6 de `pipeline::host`. Não foi encontrado benchmark direto que isolasse uma mudança D/D.1 sem instrumentação adicional; portanto não há otimização aprovada nesta fase.

## Fase E / E.1 — Compute, DXIL e shaders

O shader Card Compare foi medido diretamente na B.1. Os shaders internos de clamp e worker usam `D3DCompile`/`cs_5_1`; a tradução geral usa o tradutor interno e cacheia por conteúdo, fingerprint e configuração do host. O tamanho máximo de wave é detectado dinamicamente.

Resultados:

- `[unroll]`: rejeitado como otimização validada por ausência de ganho robusto.
- DXC/SM6.x: não executado porque `dxc.exe` não estava disponível; nenhuma ferramenta externa foi instalada.
- Wave32/FP16: não implementados sem prova de equivalência para hashes, atomics, branches e recursos.
- PSO caching: já existe cache por bytecode/root signature/estado; não foi alterado.

## Fase F / F.1 — RAM, VRAM e recursos

`shadow`, `memory`, `copystat` e `descriptor/host` foram auditados. Há pools, cópias amplas, write-watch, residência e caminhos de fallback existentes. As hipóteses de sharding do allocator e redução de locks foram rejeitadas nesta rodada por risco alto e ausência de medição específica de cena real.

Benchmark de overhead de passes executado:

- Helpers no estado anterior: mediana 23,9 us de overhead por pass.
- Helpers aquecidos: mediana 5,2 us.

O caminho de helpers aquecidos já é uma opção existente; não foi tornado obrigatório sem medição do impacto térmico/CPU no jogo.

## Fase G — integração

Não houve novas otimizações aprovadas para combinar. Integrar hipóteses não validadas violaria o critério de não promover diferenças dentro da margem. O estado final mantém somente as correções e benchmarks já comprovados como seguros, sem declarar os ganhos sintéticos como FPS do jogo.

## Validação

### Aprovados e executados

- Benchmark Card Compare direto: 100 amostras por variante/caso, RTX 3060, hashes bit a bit iguais.
- Benchmark ExecuteIndirect/barreiras: aprovado no RTX 3060.
- Benchmark de overhead de passes: aprovado.
- Testes unitários `victory-gpu`: 455 aprovados; 37 ignorados no checkpoint anterior.
- Testes WARP: 13 aprovados.
- Integração Replay/DIAG: aprovada.
- Builds Release e DIAG: aprovados; DIAG teve apenas aviso de linker.
- `git diff --check`: limpo.

### Não executados ou limitados

- `cargo test --workspace` foi iniciado, mas interrompido após ausência de progresso observável; não é contado como aprovação.
- DXC/SM6.x: não disponível.
- RTX 3060 em Replay com shader novo: não aplicável à captura antiga, que usa DXIL gravado.
- Validação manual dentro do jogo: não executada.
- PSNR isolado não foi usado como prova de equivalência funcional.

## Binários e SHA-256

| Binário | SHA-256 |
|---|---|
| `target/release/victory.exe` | `F0DFCB346EADF6CF150D9D25E0597DF3E285C7EDC84D7F688B25700A07946396` |
| `target/diag/victory.exe` | `2C4ECDF363048411ADB36208BD39875BED829D3EFC84A75A12F4892F5F8C95B1` |
| teste Release `victory_gpu-*.exe` | `D20E0611D27D4B9F66244F83FCCB764244DC03CC0C9306CFFE68C8E0A1031D36` |

## Rollback

Os commits desta rodada são independentes. Para retornar ao estado anterior à auditoria autônoma, reverta os commits posteriores a `38acb69` ou faça checkout de `38acb69` após salvar qualquer trabalho local. Os commits históricos `f043982`, `314ae7c` e `5567623` permanecem preservados.

## Conclusão

Não há, nesta rodada, evidência suficiente para declarar ganho real de FPS no jogo além das correções de integridade da Fase A e dos benchmarks sintéticos. As hipóteses sem benefício mensurável foram rejeitadas ou mantidas apenas como diagnóstico. A integridade funcional, os fallbacks genéricos e a compatibilidade NVIDIA/AMD/Intel foram priorizados.
