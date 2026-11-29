# 11 — Riscos e validação

## 1. Matriz de riscos

L = baixo, M = médio, H = alto. "Detecção" é o mecanismo que precisa pegar o problema **antes** de a intervenção ser promovida.

| Risco | V1 | C1 | C2 | C3 | U1 | H1 | C0 | S1/S2 | Detecção obrigatória |
|---|---|---|---|---|---|---|---|---|---|
| Corrupção silenciosa | L | M | **H** | M | **H** | M | M (UB latente exposto) | **H** (S2) | Oráculo de bytes por submissão (`VICTORY_UPCOPY_CHECK`, `host/upcheck.rs:33`); diferencial de shader por opcode; suíte com LTO |
| Dados obsoletos | L | M (resumo velho depois de efeito opaco) | **H** (sujeira não empurrada) | M | M (send antes do refresh) | **H** (clamp lê argumento antigo) | — | — | Fase em sombra C2/C1 com diff do conjunto copiado; oráculo de argumentos de EI |
| Aliases inconsistentes | L | M | **H** | L | M | L | — | — | Fixtures sintéticas de duas views, remap e reuso de backing (padrão `watch.rs` `mod tests`, `land/tests.rs`) |
| Deadlock | L | L | M | **H** | L | L | — | — | Fault injection (fence atrasada, readback imediato, present síncrono); timeline com `VICTORY_TIMELINE_STALL` |
| Espera em fence não submetida | L | — | M (se esperar writer) | **H** | — | M | — | — | Regra: token de fence só depois de Execute+Signal; assert em diag |
| Regressão de GPU | M (compare de cópias novas no card) | — | — | — | M (WC/GPU_UPLOAD) | L | — | M (S1 devolve trabalho) | `cardmeter`, G por timestamp |
| Pressão de VRAM | **H** | — | — | — | M | — | — | L | Linha de 5 s do árbitro; uso local ≤ orçamento −2% |
| Tráfego PCIe | ↓ (objetivo) | — | — | — | ↓/↑ | — | — | — | Nsight: vazão PCIe por direção |
| Stuttering | M (`UpdateTileMappings`, realocações) | L | M (índice em pico de escrita) | M | L | L | — | M (variantes compilando) | P95/P99; frames > 50 ms; tempo de `UpdateTileMappings` (`tiles::STATS`) |
| Regressão de streaming | M (níveis atrasados) | — | — | — | — | — | — | — | Captura parada a 10 s: nenhum nível faltando |
| Perda de equivalência de shader | — | — | — | — | — | — | — | **H** | Diferencial exato com WARP/referência; fallback genérico |
| Redução involuntária da carga gráfica | M (pop-in) | — | — | — | — | — | — | — | Mesma posição A/B, diferença de imagem; contagem de draws igual |
| Ganho falso por omissão de trabalho | L | M | **H** | L | M | **H** | — | **H** (recusas) | Contagem de draws, dispatches, bytes e programas **recusados** igual entre braços; S1 obrigatório antes de medir S2 |

## 2. Armadilhas de medição já documentadas (relatório §12 e findings)

1. O primeiro processo reinicia depois de ~30 s: só o segundo vale.
2. O F1 pode trocar o perfil sem aviso: conferir console, resolução e DLSS em todo run.
3. Instrumentação profunda perturba o FPS: separar runs de correção e de desempenho.
4. Janelas fixas perdem eventos disparados pelo jogador: usar tecla de disparo.
5. Nunca medir com a debug layer (exceto no teste de tiles no card, que é teste e não A/B).
6. Contadores de GPU exigem administrador.
7. **Um contador chamado "on the GPU" já foi lido errado como execução** (relatório §3). Toda leitura de G vem de timestamps da fila ou do Nsight.
8. A RAM instável invalida tudo (relatório §9).
9. **Nova:** registrar a largura do link em todo run. Uma mudança de x8 para x16 entre braços invalida o par.
10. **Nova:** registrar o número de programas recusados. Se mudar entre braços, a carga não é a mesma.

## 3. Quando uma intervenção é considerada bem-sucedida

Todos os itens abaixo, nesta ordem:

1. Testes unitários e de fixture verdes no runner sem GPU (CI: dois clippy e um test).
2. Fase em sombra (C1, C2, H1, U1): zero divergência em 30 min de jogo com alias, remap, I/O e streaming.
3. Run de correção: oráculo upcheck sem aviso; imagem igual ao controle em 5 posições fixas (dia/noite, interior/exterior, veículo).
4. Run de desempenho: ≥ 3 pares ABAB, mediana melhor que a dispersão, P95 sem piora, contagens de trabalho iguais.
5. Soak de 30 min sem `DEVICE_REMOVED`, deadlock ou crescimento de memória.
6. Só então o padrão muda, e em commit separado.

## 4. Riscos do plano como um todo

- **H-BUS falsa:** V1 dá ~0 e o plano perde a maior alavanca de GPU. Mitigação: o M0-R decide antes do código, e o plano B (H1) está definido.
- **Superestimativa de B:** se as bolhas não encolherem com folga, o provável cai de ~24 para ~22 fps.
- **Baseline histórica obsoleta:** se ela for anterior a `GPU_RO_SKIP`, C hoje pode estar em 35–40 ms e não em 45. O plano não muda (a GPU continua limitando), mas C1/C2 perdem prioridade em favor da GPU.
- **Conflitos de merge em `host.rs`** (17.361 linhas): regiões atribuídas por agente (doc 09), merge sequencial, rebase obrigatório.
