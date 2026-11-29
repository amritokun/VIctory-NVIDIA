# 04 — Ranking A: maiores ganhos potenciais de FPS

## Convenções

- **Bases:** B1 = cena pesada de 75 ms (13,3 fps). B0 = cena de referência a pé, 55 ms (18 fps, histórica). D = dirigindo em slow mode, 90–125 ms (8–11 fps, histórica).
- **ΔC / ΔG** são economias **internas** (ms/frame) na faixa pessimista / provável / otimista. **ΔT** é o ganho de frame pela regra `max(C,G) − max(C−ΔC, G−ΔG)` no regime indicado. Não se somam linhas.
- Quando o regime não está provado, o ΔT vem condicionado: "se CPU-crítico" ou "se GPU-crítico". O G0 decide.
- "Provável" quer dizer o valor de planejamento com a evidência atual. Zero é sempre possível.

## Ranking A

A ordem é pelo **ganho líquido provável de frame no regime em que a intervenção atua**, ponderado pela força da evidência. Facilidade não pesa.

| # | ID | Intervenção | Regime | ΔT provável | FPS provável | Evidência |
|---|---|---|---|---|---|---|
| 1 | **A01/A02** | Eliminar o slow mode (contenção da COPY de texturas, ou spill sob pressão) | Dirigindo | −25 a −45 ms | **D: 8–11 → 13–16** | L forte para o mecanismo, causa não isolada |
| 2 | **A06** | Coerência por evento (resumo por lista C1 → refresh por evento C2) | Normal, se CPU-crítico | −5 a −10 ms | B1 +1 a +2; B0 +0 a +2 | L (85–89% sem cópia) + C |
| 3 | **A04** | Esperas artificiais de dependência no submit | Normal, se CPU-crítico | −2 a −6 ms | B1 +0,4 a +1,2 | L forte (3080: +16%) para a família; a instância remanescente não foi medida |
| 4 | **A07** | Perfil de compilação (ThinLTO → LTO + CGU=1 → PGO) | Toda CPU da ponte | −2 a −4 ms | B1 +0,4 a +0,8 | Prática de Rust; nada local |
| 5 | **A14** | Reinvestir VRAM liberada em cópias e janelas quentes | GPU-crítico, dirigindo | 0 a −5 ms G | 0 a +1 | **Colhida em parte** (EV07); o resto depende do replay |
| 6 | **A12** | Helpers GPU: clamps de produtores já submetidos, patch de EI idêntico, compare por primeiro consumidor | GPU-crítico | −1 a −2 ms G | 0 a +0,5 | L (trocas, helpers 8,6–9,8 ms) |
| 7 | **A13** | Upload com bytes mínimos e colocação por classe | GPU-crítico | −1 a −2 ms G | 0 a +0,5 | L (26–28 MB/frame) |
| 8 | **A05** | Prova de limpeza local (P04 prova por gap, P01 snapshots mortos, P02/P03/P05 walks) | CPU-crítico | −1 a −3 ms | B1 +0,2 a +0,5 | C forte, frequência desconhecida |
| 9 | **A15** | Submissão em dois estágios / dois frames em voo | CPU serial | −3 a −8 ms | +0,5 a +1,5 | C + I; risco muito alto |
| 10 | **A09** | Admissão de workers de PSO durante gameplay | Streaming | 0 a −2 ms no trecho | Lows | I (SMT); sem medição |
| 11 | **A17** | Wave64 / cadeia mesh | GPU-crítico | −0,5 a −1,5 ms G | +0 a +0,3 | L (teto 1–3 ms, 212 barreiras necessárias) |
| — | **A16** | Recusas wave64 e passes omitidos (**débito**) | GPU | **+0,1 a +1,5 ms G** | −0,1 a −0,5 | Correção obrigatória |

**Leitura crítica.** No regime normal, nenhuma intervenção isolada passa de ~+2 fps em B1. O ganho grande e concentrado é o **slow mode**, porque ali um único mecanismo dobra todo passe da GPU. No regime normal o caminho é **cumulativo**: A04 + A05 + A06 + A07 só valem juntos, e só até a GPU passar a limitar.

---

## Fichas

### A04 — Esperas artificiais de dependência no submit
- **Origem:** `GPU_RO_SKIP` (findings 28/11), R12 #1 (Fill CBV), R0–R7 R3, A03.1, `card_steps`.
- **Problema:** o thread de submissão espera flights (`waiting for flights`), settle ou fills porque uma escrita de shader **declarada** cobre a faixa lida. A declaração pode ser mais larga que a escrita real (extensão inteira de view, prefixo somente leitura, UAV raw sobre heap misto).
- **Evidência:** RTX 3080: `waiting for flights` 8,6 → 0,4 ms, fills de `card_steps` −74%, frame −6,5 ms (+16%). 5070 Ti: settle de 226–326 ms por um fill de 0x20 bytes. No 4070/HEAD a espera não foi medida.
- **Arquivos e funções:** `host.rs:8669` `Host::submit` (bloco "waiting for flights it reads from", `:8754`); `shadow.rs` `shader_writes`/`gpu_writes`; `host/card_steps.rs:1523` `take_steps`, `:1036` `record`; `victory-hle/src/modules/xmem.rs` (proteções `PAGE_GRAPHICS_*`); `descriptor/host.rs` `buffer_copy` (extensão de view).
- **CPU:** pess 0; prov −2 a −6 ms; otim −8 ms (teto = espera medida no G0).
- **GPU:** 0 a +0,5 ms (prelude de card steps, se mais fills forem para a GPU).
- **Frame:** igual à espera eliminada se a cadeia CPU for crítica; 0 se a GPU limitar.
- **FPS:** B1 +0,4 a +1,2; B0 +0 a +1,5.
- **1% / 0,1% lows:** melhoram se as esperas forem caudais (é típico: a espera depende de qual flight está no ar).
- **Stutter:** reduz os picos de espera do submit.
- **Complexidade:** média. Primeiro atribuir a causa: o log já nomeia o bloqueador ("blame line"). Depois estreitar **uma** classe de declaração.
- **Risco:** alto de dados obsoletos se a declaração encolher sem prova. Mitigação: modo de checagem no estilo `VICTORY_GPU_RO_CHECK`, que mantém a declaração larga e verifica cada peça.
- **Dependências:** G0 (L-3).
- **Validação:** só no jogo (é CPU). ABAB com `VICTORY_AB` quando o switch for vivo; senão, pares de processo. Oráculo de checagem com 0 avisos; `VICTORY_UPCOPY_CHECK=1` em run de correção.
- **Aceitar:** frame mediano −2 ms além da dispersão A/A, P95 sem piora, 0 avisos do oráculo. **Abandonar:** `waiting for flights` + settle < 2 ms/frame no G0 (nem começar), ou o bloqueador é uma escrita real.

### A05 — Prova de limpeza local
- **Origem:** R10 P01–P05, R12 #2, R0–R7 R1.
- **Problema:** a submissão refaz provas e walks já resolvidos, e o fallback cai para a faixa inteira quando **qualquer** escrita pendente a toca.
- **Evidência:** EV13–EV16. Historicamente, writer GPU é o maior motivo de fallback (~2.400/frame).
- **Arquivos:** `shadow.rs:6247` `update_ranges`, `:6416` `update_free`, `:6288` `nothing_new`; `host.rs:12458` `refresh_front`, `:12686` `flush_all`, `:12341` `copy_spans`; `watch.rs:228` `ahead_snapshot_into`; `queue/behind.rs` `joinable`.
- **CPU:** pess 0; prov −1 a −3 ms; otim −4 ms. P01 sozinho ≈ 0,1 ms (certo, mas pequeno).
- **GPU:** 0.
- **Frame / FPS:** B1 +0,2 a +0,5 fps se CPU-crítico.
- **Lows / stutter:** neutro.
- **Complexidade:** P01 baixa; P04 média; P02/P03/P05 baixa–média.
- **Risco:** P01 baixo; **P04 alto** (bytes obsoletos em gap mal provado).
- **Dependências:** G0 (L-3: só vale se os refreshes ainda custarem ≥ 8 ms). P04 informa A06.
- **Validação:** fase em sombra (calcula a decisão nova, executa a antiga, compara os bytes copiados por submissão); upcheck; ABAB.
- **Aceitar:** submit −1,5 ms reproduzível, 0 divergência em 30 min com alias/remap/I/O. **Abandonar:** provas positivas nos gaps < 30% dos fallbacks de writer.

### A06 — Coerência por evento (C1 → C2)
- **Origem:** R9 C1/C2, A02.1, Liberty R8.1, R0–R7 R1/R4.
- **Problema:** custo O(pedidos × bindings) no thread serial para provar que nada mudou.
- **Evidência:** EV12 (14–19 ms, 85–89% sem cópia).
- **Arquivos:** `watch.rs` (`Journal::note`, índice de intervalos novo), `shadow.rs` refresh, `host.rs` `Batch`/flush, `list.rs` Close, `list/thin.rs` (fim de gravação); módulos novos `host/summary.rs`, `shadow/evented.rs` (seguir o padrão `foo.rs` + `foo/`).
- **CPU:** pess 0 (abandono); prov −5 a −10 ms; otim −12 ms. Sobrepõe A05: não somar.
- **GPU:** 0.
- **Frame:** até ΔC se CPU-crítico; depois a GPU limita.
- **FPS:** B1 +1 a +2; B0 +0 a +2 (só com G caindo).
- **Lows:** neutro a melhor. **Stutter:** risco de pico no índice em rajadas de escrita.
- **Complexidade:** alta. **Risco:** alto (dados obsoletos, aliases).
- **Dependências:** A05/P04 (cobertura), G1.
- **Validação:** as regras de R9 doc 04 §4: rota por shadow decidida uma vez, o shadow Evented nunca entra no caminho antigo, fase em sombra com diff de bytes.
- **Aceitar:** ≥ 70% dos pedidos em shadows Evented, custo do índice < 25% do custo atual, 0 divergência em 30 min, refreshes −5 ms. **Abandonar:** cobertura < 70% (fica só P04).

### A07 — Perfil de compilação
- **Origem:** R9 C0, R10 P11, A02.7.
- **Problema:** o release usa `codegen-units` padrão e não tem LTO (`Cargo.toml:72-73`). O código quente da ponte cruza crates (`victory-gpu` ↔ `victory-hle` ↔ `victory-formats`).
- **Evidência:** C. O ganho típico em Rust é de 3–10% em código com muitas chamadas entre crates; não há medição local.
- **Arquivos:** `Cargo.toml` `[profile.release]` (o `diag` herda).
- **CPU:** pess 0; prov −2 a −4 ms (3–6% de uma cadeia de 60–75 ms); otim −5 ms. Também acelera thin, refresh largo e relay.
- **GPU:** 0.
- **FPS:** B1 +0,4 a +0,8 se CPU-crítico.
- **Lows:** leve melhora. **Stutter:** neutro.
- **Complexidade:** baixa (configuração). Custo de build alto (fat LTO + CGU=1 pode passar de 2× o tempo de link).
- **Risco:** baixo–médio: LTO pode expor UB latente em ~2.460 blocos `unsafe`.
- **Dependências:** nenhuma. **Verificar** que `victory-gpu/build.rs` não leva o perfil do workspace ao `VICTORY_TRANSLATOR`: pela leitura do R11 ele hasheia o `Cargo.toml` de `victory-shader`, o `Cargo.lock` e o toolchain, então o cache de shaders se mantém.
- **Validação:** CI completa, `cargo test` em release com LTO, ABAB no jogo (o replay não mede CPU de preparação).
- **Aceitar:** `preparing` −3% e frame −1,5 ms reproduzíveis. **Abandonar:** < 1%, ou qualquer teste que falhe só com LTO (investigar o UB, não promover).

### A12 — Helpers GPU
- **Origem:** R9 H1, R10 P12, A04 #2/#6, A03.3, R12 #4.
- **Problema:** clamps de EI abrem trocas graphics↔compute (~74/frame); patches de EI idênticos; compare/hash em pontos que forçam dreno.
- **Evidência:** EV18, EV19.
- **Arquivos:** `indirect.rs` (~387), `indirect/batch.rs`, `indirect/merge.rs`, `host/card_steps.rs`, `host.rs` card_before/card_take.
- **CPU:** ~0. **GPU:** pess 0; prov −1 a −2 ms; otim −3 ms.
- **FPS:** 0 em regime CPU-crítico; +0,3 a +0,5 em GPU-crítico; ajuda no slow mode.
- **Lows / stutter:** neutro.
- **Complexidade:** média. **Risco:** alto (argumentos de EI obsoletos).
- **Dependências:** G0 (teto pelo replay).
- **Validação:** **replay primeiro**: `--skip-clamps` e `--skip-hash-passes` dão o **teto** (não são correções). Só começar se o teto passar de 2 ms. Depois, `--compare` com a mudança real e imagem idêntica.
- **Aceitar:** replay G −1 ms com imagem e bytes iguais; jogo sem piora de P95. **Abandonar:** teto < 2 ms.

### A13 — Upload
- **Origem:** R9 U1, R0–R7 R2, A01.4, A04 #1, R12 #3.
- **Problema:** 26–28 MB/frame pelo link x8; três passagens sobre bytes sujos (refresh → send own → GPU).
- **Arquivos:** `host/send.rs:351` `take`, `:213` `on_card`, `Own::record`; `shadow.rs` `copy_stale`.
- **CPU:** −1 a +1 ms. **GPU:** pess 0; prov −1 a −2 ms; otim −3,5 ms.
- **FPS:** 0 a +0,5. **Lows:** melhora sob streaming.
- **Complexidade:** média. **Risco:** médio–alto (bordas, WC, VRAM).
- **Dependências:** A02 (folga), A06 (diff fundido).
- **Validação:** no jogo (o replay trata as cópias de CPU à parte); contadores de bytes e de padding.
- **Aceitar:** bytes −40%, G de upload −1 ms, C sem piora. **Abandonar:** a escrita WC consome a economia.

### A14 — Reinvestir VRAM
- **Origem:** R9 V1 (resto), E4.
- **Problema:** dados lidos a cada frame que ainda moram na RAM do PC.
- **Evidência:** colhida em parte (EV07). O resto é desconhecido.
- **Arquivos:** `host/vram.rs` `decide`/`admission`, `shadow.rs:358` `card_limits`, `:641` `window_card_most`, caminho do lado tardio de janela (`f604c6ff`).
- **GPU:** pess 0; prov 0 a −3 ms; otim −5 ms. **CPU:** −0,5 a −2 ms (snapshots).
- **FPS:** 0 a +1; mais dirigindo se o slow mode for spill.
- **Complexidade:** média. **Risco:** thrash do VidMM.
- **Dependências:** A03 (liberar VRAM sem flicker), A02.
- **Validação:** replay `--compare --buffers vram` e `--only-buffers` dão o teto. **Só começar se o teto passar de 3 ms.**
- **Aceitar / abandonar:** os critérios do R9 doc 10 (local ≤ orçamento −2%, G −3 ms ou slow mode −30%).

### A15 — Submissão em dois estágios
- **Origem:** R9 C3, A02, 5070 Ti ("one lever left").
- **Problema:** uma submissão por vez, "from preparation to copy-back".
- **CPU serial:** pess 0/regressão; prov −3 a −5; otim −8 ms. **Complexidade e risco:** altos (deadlock, fence não enviada).
- **Dependências:** A06 estável. **Aceitar:** 0 deadlock em 60 min com injeção de falhas; C −3 ms.

### A17 — Wave64 / mesh
- **Origem:** R9 S2, A04 #3/#4/#8.
- **GPU:** −0,5 a −1,5 ms. **Validação:** replay `--shaders <pasta>` com DXIL alternativo e `--compare --shaders-b`; diferencial por opcode. **Dependência:** A16.
- **Abandonar:** sem delta no replay.
