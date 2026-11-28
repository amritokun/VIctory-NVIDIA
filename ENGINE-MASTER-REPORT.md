# Engine Master Report

## Resultado atual

Branch: `experimental/engine-reconstruction`  
Base: `b104c44`  
Commit de implementação: `22f4546`

A única implementação nova aprovada é a deduplicação concorrente de conversões
por chave no cache de shaders. Ela passou 8 testes, incluindo um teste com oito
threads e uma única conversão efetiva. Release e DIAG compilaram sem erros.

Não foram declarados ganhos de FPS, frametime ou gameplay. O benchmark Card
Compare `[unroll]` foi rejeitado, e os ganhos de ExecuteIndirect/overhead de
passes permanecem sintéticos. DXC, Nsight e validação manual do jogo não foram
disponibilizados.

Hashes SHA-256 no checkpoint H.3:

- `target/release/victory.exe`: `00D00BDBAAA43F87689C97ADACB034CB4BB6A833FB9E2004B319BE759C672A45`
- `target/diag/victory.exe`: `2C4ECDF363048411ADB36208BD39875BED829D3EFC84A75A12F4892F5F8C95B1`

O teste completo de `victory-gpu` passou com 455 testes e 37 ignorados. O teste
completo de `victory-shader` foi iniciado, mas interrompido após ausência de
progresso observável; não é contado como aprovado. `cargo test --workspace`
teve a mesma limitação. `cargo test -p victory-pipeline` passou com 8 testes.

## Validation update

The real DIAG profile was rebuilt with `cargo build --profile diag -p victory
--features diagnostics`. The executable is 16,067,584 bytes with SHA-256
`6CF4E4C9DA65784CCF72E77456573B500ECEA3209E5DCD2E6E644512A5EAE961`. Release
is 11,515,904 bytes with SHA-256
`00D00BDBAAA43F87689C97ADACB034CB4BB6A833FB9E2004B319BE759C672A45`.

The complete `victory-shader` test executable progressed to the high-cost
permlane case, which was terminated by the operational timeout and is not
counted as passed. The barycentric hardware+WARP and D3D12 intersection tests
passed. `cargo test --workspace` was also interrupted without observable progress.

## Checkpoint H/I/J atual

Novos checkpoints validados: `88b3ca3` (compilador DXC host opt-in), `9b5de7e`
(isolamento do permlane) e `da7979c` (benchmark Card Compare A/B/C). O DXC é
selecionado somente por variáveis de ambiente e o tradutor original permanece
como fallback.

O laboratório sintético O0/O3 foi executado com validação DXIL. Card Compare
DXC foi medido em 100 amostras alternadas na RTX 3060; os hashes permaneceram
iguais, mas as diferenças de tempo ficaram dentro da variação e não foram
promovidas. Não há ganho comprovado de jogo ou Replay.

## Binaries finais do checkpoint 85a0eb9

- `target/release/victory.exe` — 11.503.104 bytes, 2026-11-28 11:06:30,
  SHA-256 `0E7CAE1F5B3C88717D23860361A37958046DA8EE2AEDC234FDE8874962B620EF`.
- `target/diag/victory.exe` — 16.114.688 bytes, 2026-11-28 11:07:38,
  SHA-256 `333463E144B3F6A1A7125CC6E74C5131489F83550B8059D9D9B687B65A1A5DFD`.

Comandos executados: `cargo build --locked --release -p victory` e
`cargo build --locked --profile diag -p victory --features diagnostics`.
Ambos concluíram com zero erros e apenas o warning de mensagens do linker.

## Rollback

Reverter `22f4546` retorna ao estado de referência `b104c44`; a branch
`experimental/v28-optimization` não foi alterada.

## Restrições preservadas

Nenhum driver, Windows, registro, BIOS, arquivo do jogo, DRM, save, cache
existente ou captura original foi modificado. As fases K–O não foram iniciadas.
