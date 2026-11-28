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

## Nova rodada de otimização profunda — checkpoint 2026-11-28

A auditoria foi direcionada pelos custos já medidos: preparação/submissão, cópias de buffers, descriptors e copy-back. `VICTORY_RELAY=2`, `VICTORY_RELAY_COPY=1`, `VICTORY_JOIN_COPIES=1`, refresh paralelo, `VICTORY_LAND_ECHO` e `VICTORY_UNDER_WIDE` já estavam ativos no perfil experimental; não foram promovidos novamente como alterações novas. `VICTORY_SEND_CHANGED=1` foi rechecado no teste de refresh e piorou o caminho medido, além de possuir regressões gráficas documentadas, portanto continua desativado.

Foi implementada uma otimização isolada no caminho de descriptors em [crates/victory-gpu/src/draw.rs](./crates/victory-gpu/src/draw.rs): a seleção de índices de tabelas dinâmicas usa armazenamento inline para até 64 índices e faz spill para `Vec<u32>` apenas em tabelas maiores. A ordenação, deduplicação, lookup, criação de slots, dependências e descarte seguro não foram alterados. Os testes cobrem seleção pequena, spill e equivalência da lista ordenada.

Validação desta alteração:

- `cargo test --locked -p victory-gpu --lib selected_indices_tests`: 2 aprovados.
- `cargo test --locked -p victory-gpu --lib`: 459 aprovados, 37 ignorados, 0 falhas.
- `git diff --check`: aprovado.
- Não foi iniciado gameplay e não foi repetido o Replay antigo: a captura já contém command lists gravadas e não reexecuta a preparação de descriptors que foi alterada. Assim, não há ganho de Replay ou gameplay medido nesta rodada.
- A alteração é aprovada como redução de alocação no caminho CPU, não como ganho comprovado de FPS. O baseline prático permanece aproximadamente 9 FPS; a meta de 30 FPS continua sem comprovação.

Builds deste checkpoint (working tree após `62ac140`, pois a escrita do índice Git foi bloqueada pelo ambiente):

| Perfil | Caminho | Tamanho | SHA-256 |
|---|---|---:|---|
| Release | `target/release/victory.exe` | 11.501.056 bytes | `7B3F7C73CC4684CB7786616C7AD2EC37515B20E6782DEFAEAAC3ACABC0795C7E` |
| DIAG | `target/diag/victory.exe` | 16.114.688 bytes | `066925647058596C1FDDA618945EE38D9FFCD088B148B45A937A317491BB239D` |

Os binários anteriores foram preservados em `artifacts/deep-opt-20261128/before-build/`, com hashes `9AD6B021BDF59D83AB636B69A17DD8E8BBA78C997E4DED2C9B6A54BDEA19C835` (Release) e `8A4ACE1F4D25C320D2A90D3899AD673349CBE8F641975D373F2C5A7119EA21F4` (DIAG).

O hash esperado pelo launcher foi atualizado para o DIAG final. `powershell.exe -NoProfile -ExecutionPolicy Bypass -File tools/gameplay-launcher.ps1 -SelfTest` terminou com código 0 e `-SelfTestStreams` terminou com `STREAM_SELFTEST=0`. Nenhum desses testes inicia o jogo.

As hipóteses de alterar waits tardios, buffers de card, `SEND_CHANGED`, root UAV bounds, Wave32 e métodos de criação de pipeline não foram promovidas: ou já estavam ativas, ou exigem dados de cena/hardware não disponíveis sem alterar semântica, ou podem descartar trabalho. O método de criação de pipeline desconhecido em `device.rs` permanece fallback `E_NOTIMPL` até que o layout real da descrição seja identificado; responder sucesso sem criar um PSO seria incorreto.

## Fase de compatibilidade sintética - checkpoint atual

Foi implementado encaminhamento conservador de `CheckFeatureSupport` para as
estruturas PC conhecidas de Shader Model e Options1-19 em
[device.rs](crates/victory-gpu/src/device.rs). Options0 e métodos ainda não
identificados permanecem separados/fallback.

`DispatchMeshX` indireto usa o caminho existente de `ExecuteIndirect` para um
registro de três contagens `u32` sem flags/payload; layouts desconhecidos
continuam rejeitados com diagnóstico. O Replay sintético confirmou um mesh
draw indireto e imagem/hash BLAKE3 `4aaec8b6026567d0` sem descarte.

O launcher recebeu seleção Series X/S e resolução, logs por execução e bloqueio
por PID; `-SelfTest` e `-SelfTestStreams` passaram sem iniciar o jogo.

Validação final: `victory-gpu` Release 460 aprovados/37 ignorados; DIAG 516
aprovados/37 ignorados; WARP 13/13; Replay 1/1; `victory` 29/29. A suíte do
shader foi executada, mas não aprovada: 292 passaram, 1 falhou no formato
normalizado 10-bit de índice 4 por timeout de dispatch, e 5 foram ignorados.

Builds finais desta rodada:

- Release: `target/release/victory.exe`, 11.491.328 bytes, SHA-256
  `E0F8B1CACA120A0C2EF4D1CDE5BBBDC593ABE0D95E542FA1B1F1D3EE84FB16D3`.
- DIAG: `target/diag/victory.exe`, 16.091.648 bytes, SHA-256
  `6259098F5B54C014FA7F37B02CD103B62C8B63A59A00A603636D29CD94D2E3C4`.

Os binários que existiam antes do build foram preservados em
`artifacts/compatibility-20261128/before-build/`; a referência DIAG do
launcher foi atualizada para o hash acima.

O fechamento desta rodada repetiu os testes focados das alteracoes: 4/4
passaram (`SelectedIndices`, categorias de falha indireta e metadados de
`DispatchMeshX`). `-SelfTest` e `-SelfTestStreams` passaram. O `-SelfTestGpu`
nao foi promovido: o DIAG detectou a RTX 3060 e inicializou Streamline/DLSS,
mas `upscaler-check --device` ficou sem conclusao apos o aviso de dimensao
`0 x 0`. Nao houve execucao do jogo, carregamento de conteudo externo ou
download. Isso mantem a separacao entre testes aprovados e o diagnostico
bloqueado; nao ha ganho de gameplay comprovado.

## Estabilizacao, compatibilidade e desempenho - checkpoint 2026-11-28

O DIAG anterior e o atual foram executados com o mesmo ambiente isolado. Ambos
detectaram a RTX 3060/SM 6.8 e expiraram dentro de
`slDLSSGetOptimalSettings` para DLSS Performance 1280x720 -> 2560x1440, depois
do aviso `getOptimalSettings invalid size (0 x 0)`. Portanto o timeout e
preexistente no caminho nativo do SDK, nao uma evidencia de regressao causada
por `device.rs`. O código continua mantendo DLSS habilitado e registra o ponto
exato da chamada, sem transformar timeout em sucesso.

Foram validados 462 testes Release de `victory-gpu`, 518 testes DIAG de
`victory-gpu`, 29 testes do binário `victory`, todos sem falhas; regressões
focadas de Streamline, SelectedIndices, ExecuteIndirect/DispatchMeshX e
categorias de diagnóstico também passaram. O teste mínimo do formato
normalizado 4 passou na tradução e validação DXIL, mas a equivalência com
dispatch para todos os códigos continua bloqueada pelo runner de GPU. A suíte
completa de `victory-shader` não foi promovida. Não há ganho de gameplay ou FPS
real comprovado.

O launcher agora seleciona explicitamente Release/DIAG para o perfil B,
bloqueia execuções simultâneas A/B, exporta o diagnóstico e referencia o hash
DIAG atual. `-SelfTest` e `-SelfTestStreams` passaram; `SelfTestGpu` encerra
controladamente com `timeout`/código 1 porque o SDK não retorna. Nenhum jogo,
conteúdo externo, DLL, driver, cache original ou SDK foi alterado.

Builds do working tree atual no branch `experimental/engine-reconstruction`:

| Perfil | Caminho | Tamanho | SHA-256 |
|---|---|---:|---|
| Release | `C:\Users\rilld\Downloads\Victory-NVIDIA-V28\target\release\victory.exe` | 11.520.512 | `8B6E444CF76837C659920723473DCCB45473E345BD823F643A95D0036393BD5D` |
| DIAG | `C:\Users\rilld\Downloads\Victory-NVIDIA-V28\target\diag\victory.exe` | 16.087.040 | `098E15C38138BDECAE00EF3324CAB98F63B3281604E12D20B47CC3131D554FC5` |

Os binários anteriores estão preservados em
`artifacts/stabilization-build-backup-20261128-1800/`. O working tree possui
alterações locais, portanto os hashes são de uma compilação não commitada e
não de um novo commit.

### Checkpoint final de estabilização — 2026-11-28

O backup corrigido contém `victory-release-before.exe` (SHA-256
`7B3F7C73CC4684CB7786616C7AD2EC37515B20E6782DEFAEAAC3ACABC0795C7E`) e
`victory-diag-before.exe` (SHA-256
`A676F549586AAA8A1FCE4974924DC5D8401AB9B7B441A156FCCCF0C347480EE4`). O
Release que havia sido sobrescrito no nome antigo não está disponível e não foi
declarado como recuperado.

O runner shader em lote preservou os casos completos: a suíte terminou com
294 aprovados, 0 falhas e 5 ignorados; os ignorados correspondem a limitações
de wave32/WARP e foram registrados como não executados. O caso `(50, 10,
false)` passou em hardware e WARP, e a comparação legado/lote usou as mesmas
entradas e saídas. O ganho observado é somente do harness de validação (4,841 s
para 0,797 s na mediana de 64 casos), sem evidência de ganho de gameplay.

Commits desta etapa: `4ee115f`, `d73a197`, `f31ad08`, `fceac6b`, `920171e` e
`1ca0fc1`. O timeout de `slDLSSGetOptimalSettings` permanece aberto; o
launcher o classifica como falha/timeout, sem transformar ausência de retorno
em sucesso.
