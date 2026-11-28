# Hash Optimization — Fase B

## Hipótese e implementação

O shader `CARD_COMPARE` reduz 64 estados de hash. O trip count é constante, mas a redução precisa continuar serial e na ordem original para permanecer equivalente ao hash CPU e aos hashes armazenados. O atributo HLSL `[unroll]` foi avaliado somente nessa redução. Nenhuma leitura, escrita, barreira, fence ou comparação foi removida; como não houve ganho robusto, o default permanece `[loop]`.

## Validação executada

- `cargo test -p victory-gpu`: 455 aprovados, 36 ignorados.
- Testes determinísticos novos, hash amplo CPU/plain: aprovados.
- WARP Card Compare com `--features diagnostics`: aprovado.
- Replay D3D12 de integração com `--features diagnostics --test replay`: 1/1 aprovado.
- Build Release e DIAG: aprovados; somente aviso de saída do linker.
- `git diff --check`: aprovado.

## Resultado e limitações

Não há atribuição honesta de ganho de desempenho nesta captura: o replay usa o DXIL antigo gravado. A alteração é segura e compilável, mas precisa ser medida em nova captura com o pipeline atualizado antes de ser considerada ganho real.

A suíte completa do workspace apresentou falhas temporais preexistentes em testes `watch` (454 aprovados, 1 falha, 36 ignorados); execuções isoladas relevantes passaram. Nenhum erro foi observado nos arquivos alterados.
