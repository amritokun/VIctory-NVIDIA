# Shader Compiler

Auditoria H.1/H.2 realizada sem modificar o tradutor.

- O tradutor interno possui IR, lowering, emissão DXIL e testes específicos de
  waves, barriers, resources e validação.
- A configuração de wave é detectada dinamicamente pelo host; não foi fixada
  para RTX 3060.
- `VICTORY_F16_NEAREST`, wave-wide, loop limits e demais switches entram na
  identidade do cache.
- DCE, folding, propagação e alterações de ordem não foram reimplementados sem
  um caso mensurável e prova de equivalência.
- `[unroll]` do Card Compare foi medido diretamente na B.1 e rejeitado como
  ganho robusto.

O benchmark que recompila PSOs diretamente na RTX 3060 está em
`crates/victory-gpu/src/indirect/card_compare_bench.rs`.
