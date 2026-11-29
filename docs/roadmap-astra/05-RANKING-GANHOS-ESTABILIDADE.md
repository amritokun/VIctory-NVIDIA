# 05 — Ranking B: maiores ganhos potenciais de estabilidade

"Estabilidade" aqui reúne quatro coisas: **(a)** nada trava nem cai, **(b)** frame pacing sem regimes e sem picos, **(c)** imagem correta e completa, **(d)** memória sob controle num PC de 32 GB.

## Pré-condição P0 (hardware, fora do software)

| Item | Por quê | Como |
|---|---|---|
| RAM estável | Corrupção de leitura em cache (EV37) invalida toda medição e simula bugs | Teste de leitura em cache contra leitura sem buffer (relatório §9); XMP e tensões revisados depois de mudar a BIOS |
| Link PCIe | x8 corta o barramento pela metade (EV23) e é covariável de slow mode, upload e spill | `nvidia-smi --query-gpu=pcie.link.gen.current,pcie.link.width.current --format=csv -lms 1000` sob carga; reassentar a placa, usar o slot primário |

## Ranking B

| # | ID | Problema de estabilidade | Gravidade hoje | Evidência | Custo para atacar |
|---|---|---|---|---|---|
| 1 | **A01 / A02** | **Slow mode dirigindo**: regime que dobra todo passe, 8–11 fps, entra e sai como estado | Máxima: é o maior custo isolado e acontece justamente no uso típico (dirigir) | EV03–EV06 | Baixo para diagnosticar (A/B ao vivo); baixo–médio para corrigir |
| 2 | **A08** | **Pipelines não prontas na primeira demanda**: draws descartados (objetos faltando), compute esperando até segundos, stutter de primeira vez | Alta ao entrar no mundo e em áreas novas; zero numa cena estática aquecida | EV30, EV32, EV34, `troubleshooting.md` | Baixo para contar (logs existentes); médio para corrigir |
| 3 | **A03** | **Flicker de folhagem** que obrigou a desligar três mecanismos de memória | Alta (imagem errada) e **bloqueia** a VRAM de A14 | `play.rs:91-100,130-132` | Alto: causa raiz desconhecida |
| 4 | **A02 (memória)** | **Pressão de memória**: commit ~45 GB, privado ~23 GB, VRAM a 98% num PC de 32 GB | Alta: OOM, paginação e picos | EV36, bug-journal (34 GiB de commit, 1,3 GiB de folga) | E1 já mede; E3/E4 já existem (opt-in) |
| 5 | **A08/A02** | **Picos de 120–190 ms com a GPU ociosa** | Média–alta (1% lows) | EV35 | Atribuição primeiro (G0 com timeline) |
| 6 | **A16** | **Trabalho omitido**: recusas wave64, `LEAVE_OUT`, construtor de RT desligado | Média (artefatos) e falsifica medições | EV26, EV27 | Médio–alto |
| 7 | **A09** | **Workers de PSO disputando núcleos** com o submit durante o streaming | Média (lows), não medida | EV31 | Baixo |
| 8 | **A11** | **Recompilação total depois de toda atualização** do tradutor ou do lockfile | Média (stutter nas primeiras horas depois de um update) | EV33 | Médio |
| 9 | **A10** | Traduções/Create duplicados | Baixa provável | R11, `shader_cache.rs:393` | Baixo |
| 10 | **A18** | Lock da fila de texturas | Baixa no perfil Series S | 5090 D, 4K | Baixo |

---

## Fichas

### A01 — Controle de admissão da COPY de texturas (ramo "contenção" do slow mode)
- **Origem:** R0–R7 doc 06 (hipótese 1), R9 X10 e braço D do M0-R, relatório §5.6/§6.
- **Problema:** o launcher liga `VICTORY_UPLOAD_AHEAD=1`. Dirigindo, o streaming põe até 96 MiB por vez numa fila COPY separada. Isso divide o barramento e o motor de memória com os passes da DIRECT, que leem pelo mesmo link x8 o que não está na VRAM. O sintoma esperado é exatamente o do slow mode (todo passe mais lento, só com streaming, some ao parar), e o mesmo mecanismo já foi provado com a COPY de uploads.
- **Evidência:** EV03, EV04, EV05. A potência subir no slow mode é compatível: mais atividade do copy engine e do controlador de memória.
- **Arquivos:** `crates/victory-gpu/src/texture/ahead.rs` (`MOST`, `BATCH`, `claim`, `Worker::work/copy`, `finish`); `host.rs:1107` `card_clock_line` (detector); `apps/victory/src/play.rs:71`.
- **CPU:** 0 a −1 ms. **GPU:** no slow mode, pess 0; prov −25 a −45 ms; otim: o slow mode some.
- **Frame / FPS dirigindo:** D 90–125 ms → 60–75 ms (13–16 fps) no provável.
- **Lows:** grande melhora dirigindo (o regime deixa de alternar). **Stutter:** remove as viradas de regime.
- **Complexidade:** baixa–média (admissão por bytes em voo e por ocupação da DIRECT, sem novo caminho).
- **Risco:** primeira exibição de textura atrasada (slot cinza ou preto por 1–2 frames, o que `SHOW_AFTER` existe para evitar). Nenhum risco de corromper bytes: só o momento da cópia muda.
- **Dependências:** G0 (L-2) **positivo**.
- **Validação:** no jogo, dirigindo, com `VICTORY_AB` alternando o controle novo; `card_clock_line` ("stood waiting for the card"); frames > 50 ms; contagem de slots mostrados com atraso; `popwatch.rs` se disponível.
- **Aceitar:** a espera da CPU pela GPU dirigindo cai para ≤ 5 ms/frame mediano (de 33–50); frames > 50 ms −50%; atraso de primeira exibição ≤ 2 frames no P95. **Abandonar:** o A/B do G0 não altera o slow mode.

### A02 — Residência sob pressão (ramo "spill" do slow mode e memória)
- **Origem:** R9 V1 (E3/E4 já implementados), A01.6 (`mirror_trim`), R0–R7 R6.
- **Problema:** com a VRAM a ~98%, o VidMM rebaixa para a RAM o que a GPU lê todo frame; não há prioridade de residência por classe.
- **Arquivos:** `host/vram.rs` (`decide`, `admission`, `presented`); `host.rs:503-526` (`residency_high`, `hot`); `resource.rs`; `shadow.rs:358,641`.
- **Mudança:** (1) medir com `VICTORY_VRAM_ARBITER=1` **e `VICTORY_LEVELS_ON_DEMAND=0` explícito**, para não religar o flicker; (2) implementar a prioridade por classe que faltou no E4 (HIGH para cópias no card, janelas, render targets e internos; NORMAL para texturas), sem `MakeResident` síncrono no submit.
- **CPU:** 0 a −1 ms (snapshots). **GPU:** dirigindo, como em A01 **se** a causa for spill; normal 0–2 ms.
- **Memória:** commit −1 a −3 GB (trims de E3, a confirmar pela linha E1).
- **Lows / stutter:** melhora se o degrau "+40% que não volta" (`host.rs:494-505`) for rebaixamento de dado quente.
- **Complexidade:** baixa (ativar) a média (prioridade). **Risco:** thrash e P99.
- **Dependências:** G0. Corre como plano B de A01 ou em seguida a ele.
- **Validação:** no jogo, a pé e dirigindo; linha E1 (local × orçamento, não local); calor de spill do E4; frames > 50 ms.
- **Aceitar:** slow mode −50% em duração **ou** frames > 50 ms −30%; local ≤ orçamento −2%; P99 ≤ +10%. **Abandonar:** nenhum efeito em 2 iterações da política (o árbitro fica como telemetria).

### A03 — Causa raiz do flicker de folhagem
- **Origem:** comentários do launcher (28/11), R9 D03 (sem saber do bloqueio).
- **Problema:** três mecanismos que liberam VRAM foram desligados pelo mesmo sintoma: levels on demand (tiles), `POOL_SMALL` (texturas pequenas em 4 KiB) e `SAMPLED_EVICT` (devolver texturas amostradas). Hipótese comum: a folhagem (alpha-tested, muitas texturas pequenas e mips) amostra um nível ou slot que fica visível **antes** dos dados, ou que é **devolvido** enquanto ainda é amostrado.
- **Arquivos:** `tiles.rs` (`levels_wanted`, mapeamento), `pool.rs` (classe pequena), `descriptor/host.rs` (`show_after`, `SLOT_EVICT`, marcas amostradas), `popwatch.rs`.
- **Ganho:** libera ~0,8–3 GB de VRAM (EV08/EV09) e desbloqueia A14. O FPS é indireto: 0 a +1 normal, mais dirigindo se o slow mode for spill. Imagem correta.
- **Complexidade:** alta (caça à causa); o replay **não** grava recursos reservados (tiled), então a validação é no jogo.
- **Risco:** médio.
- **Dependências:** nenhuma de código; prioridade depois de A01/A08.
- **Validação:** posições fixas com captura de imagem fora do repo, contadores de pop, A/B ao vivo de `POOL_SMALL` (aceita `VICTORY_AB`).
- **Aceitar:** 10 min dirigindo por áreas de vegetação sem flicker com o mecanismo ligado. **Abandonar:** se a causa exigir redesenhar a residência de texturas, manter os três desligados e aceitar a VRAM atual.

### A08 — Prontidão de pipelines (frente especial; detalhes no doc 06 §3)
- **Origem:** R11 (#3, #5, instrumentação), troubleshooting.
- **Problema:** a primeira demanda de uma PSO pode chegar com o shader ausente, a receita desconhecida, L3 ausente ou rejeitado, ou o prefetch ainda em curso. Resultado: o draw é descartado ou o compute espera.
- **Arquivos:** `pipeline/make.rs:575` `ready`, `:766-870` `prefetch`/`early_start`; `pipeline/library.rs` (store/save/compactação); `apps/victory/src/warm.rs:273` `fill_library`; `pipeline/known.rs:308` `keep_library`; `shader_cache.rs:393` `cached`.
- **CPU:** no trecho de streaming, 0 a −3 ms (Create e tradução retirados do gameplay). **GPU:** 0.
- **FPS médio:** ~0 em cena aquecida; positivo em rotas novas.
- **Lows:** o maior ganho potencial de 0,1% low dirigindo **se** o Z0 mostrar eventos.
- **Complexidade:** baixa (Z0–Z1) a média (Z2–Z4). **Risco:** baixo para bytes; médio para memória (biblioteca mapeada de GB).
- **Dependências:** G0 (L-4).
- **Aceitar:** 0 traduções, 0 Create e 0 draws descartados por PSO em gameplay numa rota conhecida, depois de preload; ≤ 1 evento/min numa rota nova. **Abandonar:** Z0 mostra < 1 evento/min já hoje (não há problema a resolver).

### A09 — Admissão de workers de compilação em gameplay
- **Origem:** R11 #2.
- **Problema:** 10 threads de PSO (abaixo do normal) em 8C/16T. Prioridade baixa não evita disputa do núcleo SMT com o thread de submissão.
- **Arquivos:** `pipeline/make.rs:1601-1660` (`worker_count_for`, `workers`), `slow_limit`, `quiet_slow_limit`.
- **Mudança mínima:** limitar só o trabalho **especulativo** (prefetch e warm) a N workers quando há gameplay e o submit é crítico; o trabalho pedido por draw mantém todos os workers.
- **Ganho:** C 0 a −2 ms nos trechos de streaming; melhores lows. **Risco:** atrasa a prontidão (conflita com A08).
- **Aceitar:** frame de streaming −1 ms sem aumento de draws descartados. **Abandonar:** sem efeito, ou mais descartes.

### A10 — Coalescer traduções e Create duplicados
- **Origem:** R11 #1. **Arquivos:** `shader_cache.rs:393` (miss → `convert_and_store` sem trava por chave), `library::pipeline`.
- **Ganho provável:** pequeno: `Shader` memoiza por objeto, e a duplicata exige objetos distintos com o mesmo container ao mesmo tempo.
- **Só fazer se** a telemetria Z1 mostrar duplicatas acima de 5% dos misses.

### A11 — Invalidação seletiva de L1 e das marcas
- **Origem:** R11 #4. **Arquivos:** `victory-gpu/build.rs:17-28`, `shader_cache::build`, `known::fingerprint`, `warm::mark_fingerprint`.
- **Problema:** qualquer comentário em `victory-shader/src`, mudança no `Cargo.lock` ou no toolchain invalida todos os shaders de todos os usuários. Depois de cada update, horas de stutter de primeira vez.
- **Risco:** alto se faltar uma dependência real na chave. Começar pelo `Cargo.lock` (dependências fora do tradutor), com teste de paridade de payload.
- **Aceitar:** um build que só muda código fora do tradutor preserva 100% dos hits.

### A16 — Débito de correção (recusas wave64, passes omitidos)
- **Origem:** R9 S1, relatório §5.7, `play.rs:124`.
- **Problema:** trabalho do console que não roda. Toda medição de FPS está **acima** da verdadeira.
- **Custo:** G +0,1 a +1,5 ms; invalida L1 (o tradutor muda), exige preload.
- **Validação:** diferencial por opcode contra a referência; replay `--shaders` para comparar a imagem.
- **Ordem:** depois de A08 (para que a recompilação seja absorvida pelo preload) e antes de qualquer otimização de shader (A17).

### A18 — Lock da fila de texturas
- **Origem:** findings 5090 D (226–277 ms de espera a cada 5 s em 4K). Baixa prioridade em Series S; só se o G0 mostrar espera relevante.
