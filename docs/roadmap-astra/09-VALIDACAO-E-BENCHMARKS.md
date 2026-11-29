# 09 — Validação e benchmarks

## 1. Princípios

1. **Replay para GPU, jogo para CPU, streaming e pipelines.** O replay host não mede preparação de CPU, a COPY de texturas, recursos reservados nem compilação em tempo real.
2. **A/B ao vivo sempre que o switch permitir.** `VICTORY_AB=<s>,<switch>` alterna o switch no **mesmo trecho e no mesmo processo**, o que elimina a variância entre partidas. Em release precisa de `--features ab`. Os switches que aceitam estão listados por `crate::ab::pick` (entre eles `VICTORY_UPLOAD_AHEAD`, `VICTORY_POOL_SMALL`, `VICTORY_JOIN_PARTS`, `VICTORY_ASYNC_SUBMIT`). Todo PR novo deve, quando possível, ler seu switch por `ab::pick` para herdar isso.
3. **Run de desempenho separado do run de correção.** Instrumentação profunda (upcheck, checagens, timeline) perturba o FPS.
4. **A/A antes de A/B.** A dispersão A/A define o menor efeito aceitável.
5. **Contagens de trabalho iguais entre os braços:** draws, dispatches, descartes, programas recusados, `LEFT_OUT`.

## 2. Roteiro do G0 (uma sessão de rig)

Builds (feitos pelo usuário):

```powershell
cargo build --release --locked -p victory --features ab          # medições de jogo
cargo build --locked --profile diag -p victory --features diagnostics   # só para gravar a captura
```

| Passo | O que fazer | Saída que decide |
|---|---|---|
| 0. Pré | RAM validada (P0). Driver fixo. Registrar no F1: console (S/X), resolução, DLSS, FG **off**. Usar o segundo processo (o primeiro reinicia após ~30 s). Cache aquecido (preload feito uma vez). | Perfil de B1 (L-7) |
| 1. Link | Durante o jogo: `nvidia-smi --query-gpu=clocks.gr,power.draw,pcie.link.gen.current,pcie.link.width.current,memory.used --format=csv -lms 1000` | x8 ou x16 (L-6) |
| 2. Cena pesada parada, 2 min | Logs do release: linha de FPS, `preparing per frame` (`submit_split_line`), `the card's clock per frame` (`card_clock_line`), linha de memória E1, linhas de drop por PSO | Maior bloco do submit (L-3); memória; regime aparente |
| 3. Cena de referência a pé, 2 min | Igual | B0 no HEAD |
| 4. Dirigindo, mesmo trajeto, ≥ 6 min | `--set VICTORY_AB=20,VICTORY_UPLOAD_AHEAD` | O slow mode segue o switch? Comparar "stood waiting for the card" e frames > 50 ms por fase (L-2) |
| 5. Pipelines | Nos passos 2–4: contar `draws dropped for pipelines not made yet`, `SHADERS STILL COMPILING`, misses de L1, loads/builds lentos; repetir 2 min de rota **nova** | Z0 (L-4) |
| 6. Captura | Build diag, `VICTORY_RECORD=<pasta fora do repo>`, criar o arquivo `<pasta>\go` na cena pesada. Ler `notes.txt` (cobertura) | Captura reutilizável |
| 7. Replay | `victory replay <pasta> --loops 21`; depois `--compare --buffers vram`; `--compare --skip-clamps`; `--compare --skip-hash-passes` | G puro (L-1); tetos de A14 (L-5) e A12 |

**Tabela de decisão** (preencher antes de abrir o PR-01):

| Resultado | Decisão |
|---|---|
| Fases com `UPLOAD_AHEAD=1` mostram espera CPU→GPU ≥ 2× a das fases com `0`, ou frames > 50 ms ≥ 2× | PR-01A (A01) |
| Slow mode presente e indiferente ao switch | PR-01B (A02) |
| Sem slow mode no trajeto | PR-01 = A08 se Z0 ≥ 1/min; senão vai direto ao PR-02 |
| `waiting for flights` + settle ≥ 5 ms/frame na cena pesada | PR-02A (A04) |
| Senão, refreshes ≥ 8 ms/frame | PR-02B (A05) |
| G no replay ≥ 0,9 × frame do jogo | PR-02C (GPU primeiro: A12/A14 pelo teto) |
| Teto de `--buffers vram` ≥ 3 ms | A14 entra no PR-08 com prioridade |
| Teto de `--skip-clamps` + `--skip-hash-passes` ≥ 2 ms | A12 entra no PR-08 |
| Dispersão entre pares > efeito | Repetir com menos instrumentação; não decidir |

## 3. Catálogo de benchmarks

| ID | Cena | Duração | Uso |
|---|---|---|---|
| BM-1 | Cena pesada (B1), parado | 2 min, primeiro minuto descartado | FPS e CPU do submit |
| BM-2 | Cena de referência a pé (B0) | 2 min | FPS em regime GPU |
| BM-3 | Trajeto dirigindo fixo (mesmo save, início por tecla) | 6–10 min | Slow mode, streaming, lows, PSO |
| BM-4 | Entrada no mundo (do loading aos primeiros 60 s) | 3 repetições | Prontidão de PSO (A08), memória |
| BM-5 | Soak misto | 30 min | `DEVICE_REMOVED`, deadlock, crescimento de memória |
| BM-R | Replay da captura de BM-1 | `--loops 21` | G, tetos e imagem para PRs de GPU |

## 4. Métricas e definições

| Métrica | Definição | Cuidado |
|---|---|---|
| FPS real | Frames únicos apresentados ÷ tempo, FG desligado | Nunca a linha "on the GPU": ela mede espera da CPU |
| Frame mediano, P95, P99 | Nearest-rank sobre frames individuais | Fonte por frame: PresentMon (o bug-journal registra uma sessão sem eventos; checar antes) ou as linhas por fase do `VICTORY_AB` |
| 1% low / 0,1% low | 1000 ÷ média dos 1% / 0,1% frames mais lentos | O 0,1% exige ≥ 10.000 frames (≈ 11 min a 15 fps) |
| Frames > 33,3 / > 50 / > 100 ms | Contagem por minuto | Principal métrica de stutter |
| C | `preparing per frame` (total do thread de submissão) | Separar espera (`waiting for flights`, lock) de serviço |
| G | Replay (timestamps); no jogo, o complemento da ociosidade do `card_clock_line` é um teto, não a execução | O "busy" inclui esperas dentro da fila |
| Assinatura do slow mode | `card_clock_line`: "stood waiting for the card" ≥ 20 ms/frame | Comparar por fase do A/B |
| Memória | Linha E1: commit, privado, ponte, sem categoria, local × orçamento, não local | Comparar no mesmo minuto de jogo |
| Pipelines | Draws descartados por PSO, `making`, misses de L1, Create em gameplay | Separar rota conhecida de rota nova |

## 5. Critérios genéricos

- **Aceitar um PR de desempenho:** a mediana do frame melhora mais que 2× a dispersão A/A, em ≥ 3 pares (ou ≥ 6 fases A/B ao vivo); o P95 não piora; as contagens de trabalho são iguais; o run de correção passa.
- **Aceitar um PR de estabilidade:** a métrica-alvo (frames > 50 ms, viradas de regime, eventos de PSO, commit) melhora ≥ 30% sem piorar a mediana do frame em mais que a dispersão.
- **Run de correção, obrigatório para PRs que tocam bytes:** `VICTORY_UPCOPY_CHECK=1` sem aviso; modo `_CHECK` do PR (quando existir) com 0 avisos; imagem igual ao controle em 5 posições fixas (dia/noite, interior/exterior, veículo), com capturas fora do repositório; para GPU, comparação de imagem do replay.
- **Soak:** BM-5 sem `DEVICE_REMOVED`, sem travamento e sem crescimento monotônico de commit.

## 6. Armadilhas registradas

- O primeiro processo reinicia depois de ~30 s: só o segundo vale.
- O F1 pode trocar o perfil em silêncio: conferir em todo run.
- Logs em UTC.
- Não medir com a debug layer.
- Contadores de GPU do Nsight exigem administrador.
- A largura do link é covariável: uma troca x8/x16 entre braços invalida o par.
- Mudanças no tradutor invalidam o cache L1: refazer o preload antes de medir.
- A captura de replay faz drenagem e pausa (~5 s); nada medido com o recorder ligado vale como baseline.
