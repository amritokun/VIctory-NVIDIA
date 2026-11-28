# Shader Compiler

## Permlane isolation

The permlane test now records backend, wave64, cross, fi, bc, and alias for
every case. All 32 hardware combinations passed in separate processes. WARP
reports wave lanes `4..4` and safely skips the two-row cases because it cannot
represent the required 32-lane wave. The default mode isolates all 32 hardware
and 32 WARP cases, with a 10-second per-case timeout configurable through
`VICTORY_PERMLANE_TIMEOUT_MS`. The previous apparent hang was cumulative
resource/driver cost from creating all PSOs and dispatches in one process, not
a single failing lane combination.

## Regression status

The isolated permlane test passed 65 harness results (parent plus 64 child
cases). The host-focused suite with opt-in DXC passed 135 tests and ignored 16;
the app package passed 28 tests. A complete serial `victory-shader` run was
started after the fix, but the aggregate GPU suite still exceeded the
operational observation window after the isolated cases; it is not counted as
fully approved. No individual permlane case failed.

## Official DXC and test diagnosis

After explicit authorization, only the official Microsoft `v1.9.2609`
(`dxc_2026_09_29.zip`) was used in a temporary directory. Archive SHA-256:
`AD31B1FC8443175D204F77A611FDB3EF2EC42759BDC2F1167368DE24A4A7E7F1`.
`dxc.exe` reported `1.9.2609.5`; a synthetic `cs_6_6` UAV shader with
`numthreads(64,1,1)` and `[unroll]` compiled, and `dxv.exe` returned
`Validation succeeded`. This validates the toolchain, not the internal translator.

The shader-suite stall was isolated to
`emit::permlane_tests::permlane_rows_and_inactive_sources`: it exercises
hardware/WARP, wave32/wave64, four flags, five selectors and five masks,
creating hundreds of PSOs and dispatches. It reached this test and remained in
the driver beyond the operational timeout, so it was terminated and is not
counted as passed. Adapter, D3D12 intersection, and barycentric hardware+WARP
tests passed.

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
