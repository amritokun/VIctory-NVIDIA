# Fase B.1 — Validação real do Card Compare

Data: 2026-11-28  
Branch: `experimental/v28-optimization`  
Commits preservados: `f043982`, `314ae7c`, `5567623`  
Hardware confirmado: `NVIDIA GeForce RTX 3060`  
Teste: `indirect::card_compare_bench::card_compare_100_repetitions`

## Execução

O benchmark foi executado diretamente pelo binário de testes Release, com 100
repetições por variante e caso, 666 dispatches por amostra, GPU timestamp
queries, cinco aquecimentos por variante e alternância A/B. Foram testados
buffers de 64 KiB, 256 KiB e 1 MiB, com skew 0, 16 e 32 bytes. Os casos foram
inalterado, parcialmente alterado e totalmente alterado.

O benchmark compila PSOs próprios; não reutiliza o DXIL antigo do Replay. A
variante A usa `[loop]`; B compila `[unroll]` experimentalmente.

## Shaders compilados

- A original: 4.396 bytes, BLAKE3 `1714c9f818619997b5432b866a6ee03bbf31090f2d33fe6b8964e23187fe62fb`.
- B `[unroll]`: 15.192 bytes, BLAKE3 `294a47199f9f644862e711f59280f09da71412b9f27619f1a6be2238968e4e07`.
- Diferenças de bytes A/B: 657.
- C DXC SM6.x: não executado; `dxc.exe` não estava disponível.
- D Wave32: não executado; a redução ordenada de 64 estados é serial e uma árvore Wave32 mudaria o hash.

## Resultados GPU

| Caso | A mediana | A P95 | A P99 | A GiB/s | B mediana | B P95 | B P99 | B GiB/s |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 64 KiB, inalterado | 3,0874 ms | 4,2035 ms | 4,9326 ms | 13,17 | 3,0802 ms | 4,2025 ms | 4,8476 ms | 13,20 |
| 256 KiB, parcial | 3,1191 ms | 4,1349 ms | 4,3223 ms | 13,03 | 3,1140 ms | 4,2732 ms | 5,0176 ms | 13,05 |
| 1 MiB, total | 3,1017 ms | 4,5916 ms | 5,7672 ms | 13,11 | 3,0976 ms | 5,1057 ms | 5,5951 ms | 13,12 |

Flags observadas: 0/666 no caso inalterado, 167/666 no caso parcial e 666/666
no caso total. Os hashes A/B foram comparados bit a bit e passaram em todos os
tamanhos/skews.

## Decisão

As diferenças de mediana foram `-0,23%`, `-0,16%` e `-0,13%`, sem ganho
consistente e dentro da variação P95/P99. `[unroll]` não foi promovido como
otimização validada. O default foi restaurado para `[loop]`; o commit `314ae7c`
permanece preservado historicamente e a variante continua disponível apenas no
benchmark experimental.

## Replay e substituição de pipeline

Não foi implementada substituição de pipeline durante Replay. Embora seja
possível criar um novo PSO com a mesma root signature, a substituição segura
exigiria revalidar endereços de recursos, estados, dependências, barreiras,
hashes e semântica de `compare` para cada pipeline capturado. O benchmark
isolado fornece medição real sem alterar a captura original.

## `watch`

## Validação de código

- Benchmark Release executado: aprovado, 1 teste, 100 medições A/B por caso.
- Testes unitários `victory-gpu`: aprovados, 455 executados e 37 ignorados.
- Teste de integração `replay` com `diagnostics`: aprovado, 1 executado.
- Testes WARP disponíveis: aprovados, 13 executados.
- Build Release: aprovado, 0 erros.
- Build DIAG: aprovado, 0 erros e 1 aviso de linker.
- `cargo test --workspace`: iniciado, mas interrompido após não produzir progresso observável; não é contado como aprovação.
- Os dois testes temporais de `watch` passaram 10/10 execuções focadas cada.

Os PSOs A/B são diferentes (tamanho, BLAKE3 e 657 bytes diferentes), mas produzem hashes bit a bit iguais. Não houve descarte de operações: cada variante executa os mesmos 666 dispatches e as mesmas barreiras.

`git diff f043982 -- crates/victory-gpu/src/watch.rs` não produziu diferenças.
As falhas observadas na suíte completa são preexistentes/temporais: os dois
testes falhos passaram em 10/10 execuções focadas após a Fase B. Não houve
alteração em `watch.rs` nesta fase.

Nenhuma alteração foi feita em drivers, Windows, arquivos do jogo, DRM, saves,
caches ou na captura original. A Fase C não foi iniciada.
