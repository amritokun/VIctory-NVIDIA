# Stability Validation

Testes focados de cache, Replay, WARP, D3D12, descritores e pipeline passaram
nos checkpoints registrados nas fases anteriores. `cargo test --workspace`
ficou sem progresso observável e foi interrompido; esse resultado não é tratado
como aprovação.

Os testes VALU que também concentravam milhares de dispatches agora isolam cada
formato em subprocesso, com timeout explícito. A cobertura foi executada com
sucesso: truncamento normalizado, 2/2 formatos, 16,21 s; quocientes normalizados,
6/6 formatos, 99,73 s. O formato 10-bit foi o mais lento (~33 s), mas concluiu.
O teste completo do pacote ainda não é declarado aprovado até uma execução
integral observada do binário sem interrupção operacional.
