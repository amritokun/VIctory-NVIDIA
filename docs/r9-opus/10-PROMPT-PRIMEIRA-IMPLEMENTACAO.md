# 10 — Prompt de implementação: V1, memória e VRAM (atribuir, devolver, colocar)

> **Sem trava de medição.** Por decisão do desenvolvedor (29/11/2026), o V1 não espera o experimento M0-R do doc 08. A evidência para começar é o que o rig mostra a olho nu e o que o repositório já registra:
> - **Rig (RTX 4070 12 GB, 32 GB):** logo ao abrir, ~24 GB de paginação (commit), ~20 GB de RAM e ~10 GB de VRAM, no teto do orçamento.
> - **Relatório da 4070 (§8):** ~23 GB privados, ~45 GB de commit, **~21 GB sem categoria**, VRAM a 98% do orçamento, 3,5–6,3 GB de recursos da GPU na RAM.
> - **Mesma classe de placa:** colocação em VRAM mudou passes de 42 para 0,19 ms e o jogo de 3 para 21–25 fps (`shadow.rs:284-292`, `:651-656`).
>
> A medição passa a ser feita **pelo próprio V1**: uma linha de log de memória por categoria e um par de partidas (switch desligado/ligado) no mesmo ponto.

---

## Prompt

Você vai implementar o **V1** no VIctory-NVIDIA, a partir do commit `6ce37af5` (branch `docs/rtx4070-findings`) ou do que estiver em checkout, registrando o hash. Leia antes:
- `AGENTS.md`;
- `docs/architecture.md`;
- `docs/unified-memory-audit.md` §§5–6 (o inventário do que a ponte segura);
- `docs/r9-opus/04-ARQUITETURA-ALVO.md` §5.

Regras da casa:
- **Nada do título entra no repositório.**
- Não rode `cargo fmt`.
- Não adicione dependências (o `Cargo.lock` faz parte da identidade do tradutor).
- Todo `unsafe` novo leva `// SAFETY:`.
- Switches são lidos por `toggled!`/`asked_for!` (`switch.rs`).
- Mutex envenenado → `unwrap_or_else(|e| e.into_inner())`.
- Nenhum `unwrap()` em thread do título.

### Objetivo
Numa placa de orçamento local ≤ 12 GiB e num PC de 32 GB, a ponte deve:
1. **dizer quanta memória é dela e quanta é do título**, sem build diagnostics;
2. **devolver** a memória que segura sem necessidade;
3. **usar a VRAM liberada** para o que a GPU lê a cada frame.

Isso significa colocação e retenção apenas: **nenhum byte e nenhuma semântica mudam, e nenhum trabalho do título é cortado.**

### Entregas (cada uma é um commit próprio, nesta ordem)

#### E1 — Livro-razão e linha de memória (sempre ligada, só leitura)
Novo módulo `crates/victory-gpu/src/host/vram.rs` (padrão `foo.rs` + `foo/` do `host`). Ele abre com um `//!` que explica o porquê, com as evidências acima.

**Lado PC**, em MB:
- commit e privado do processo (`procmem`, que já existe);
- **memória do título**: o que `XMemVirtualAlloc`/`XMemAllocPhysical` comprometeram (`victory-hle/src/modules/xmem.rs`). Use contador existente; se não houver, acrescente um atômico ali;
- **ponte, por pool**, lendo os contadores que já existem onde existirem (**não crie contadores paralelos**):
  - alocadores de comando (`host.rs`, perto de 1992);
  - janelas: retido e pedido;
  - lados CPU das cópias no card (`PRIVATE_CPU_BYTES` e equivalentes em `shadow.rs`);
  - snapshots;
  - staging de texturas (`texture.rs`, `STAGING`);
  - pools de upload e de send (`host/send.rs`);
  - buffers feitos antecipadamente (`ahead.rs`);
  - arenas;
- **sem categoria** = privado − título − Σ ponte.

**Lado GPU:**
- orçamento e uso local e não local (`Host::video_memory_groups`, `host.rs:15480`);
- bytes por classe: texturas, tiles de níveis, cópias no card, janelas no card, render targets, internos (hash, scratch, ahead).

**Saída:** uma linha a cada 5 s, no estilo das linhas do host, em build release, **ligada por padrão** (`VICTORY_MEMORY_LINE=0` desliga), calculada fora do thread de submissão.

**Mapa de memória:** o `copystat::log_memory_map` (hoje só em diagnostics, `copystat.rs:562`) deve ficar disponível no release sob `VICTORY_MEMORY_MAP=1`, **desligado por padrão**, rodando no máximo a cada 30 s em thread própria. É ele que vai dizer onde estão os ~21 GB sem categoria.

**Critério:** "sem categoria" ≤ 15% do privado numa partida normal. Se ficar acima disso, o próximo passo é atribuir o restante antes de E3, e isso vale como resultado.

#### E2 — VRAM: níveis de textura sob demanda por pressão
- Extraia de `tiles::wanted` (`tiles.rs:79`) a função pura `levels_wanted(requested: Option<&str>, budget: Option<u64>, arbiter: bool) -> bool`.
- Com `VICTORY_VRAM_ARBITER=1` e `requested` em `auto`/ausente, o limiar sobe de 8 GiB para **12 GiB**. Os valores `=0` e `=1` mantêm o significado atual, e a exigência de tier ≥ 2 continua.
- A decisão segue sendo tomada uma vez (as texturas nascem reservadas ou não).
- **Por quê:** a própria contabilidade estima 2,2–3,0 GB de VRAM em níveis que o título não mapeou (auditoria §5.1), e o modo automático hoje exclui a 4070.

#### E3 — RAM: devolver o que a ponte segura sem uso
Só itens com prova de que a memória está morta. Para cada um, verifique no código antes de mudar, e se a premissa não valer, registre como `shortcut:` e pule. Cada item fica sob `VICTORY_VRAM_ARBITER=1`.
1. **Staging de textura depois de um upload limpo.**
   - A premissa: o digest que diz "inalterada" vive separado dos bytes (auditoria §5.3; `texture.rs:745`, `let_go_staging`).
   - Mudança: descartar o staging assim que o upload é concluído (fence) e o digest está gravado; numa escrita nova, ele é refeito.
   - Não descartar se houver readback de textura (`texback.rs`) ou se o staging for fonte de outra coisa.
2. **Janelas: retido contra pedido.** A auditoria (§6) registra 3,3 GB retidos para 1,6 GB pedidos. Encolha a retenção até o pedido mais uma margem, nos pontos de trim que já existem (`shadow.rs::window_trim`, `let_go_idle`), com histerese.
3. **Buffers feitos antecipadamente** (`ahead.rs`): 4.096 × 64 KiB no início, até 1.024 guardados (cada um com par no card). Com o árbitro, devolva o estoque depois que a fase de carregamento termina (taxa de pedidos baixa por N segundos) e mantenha um mínimo.
4. **Alocadores de comando:** o `VICTORY_ALLOCATOR_TRIM=1` já vem ligado pelo `victory play` (`apps/victory/src/play.rs`, `SETTINGS`). Só meça na linha de E1. Não mude nada aqui se a linha não mostrar retenção alta.

**Não mexa** no lado CPU das cópias no card: ele é o destino dos refreshes e a origem dos sends (`host/send.rs`), não é memória morta.

#### E4 — VRAM: colocar por calor e proteger por prioridade
- **Calor por cópia e janela:** bytes que a GPU pode ler por frame.
  - Fonte: cada pedido `(shadow, from, to)` que entra em `Batch::refreshes` e cada faixa declarada lida.
  - Implementação: um `fetch_add(to - from, Relaxed)` por pedido, só com o árbitro ligado; EWMA (α = 1/8) no present.
  - Para cópias sem lado no card, o valor é a exposição ao PCIe.
- **Política** `fn decide(input: &Inputs) -> Caps`, pura e sem efeitos:
  - `headroom = budget − usage − reserve`, com `VICTORY_VRAM_RESERVE_MB` (padrão 768);
  - sobe um teto só com `headroom > hysteresis` (`VICTORY_VRAM_HYSTERESIS_MB`, padrão 256) **e** calor fora da VRAM;
  - desce com headroom negativo por ≥ 2 s;
  - espera 1, 2, 4… até 30 s antes de subir de novo depois de descer;
  - teto ≤ `budget − reserve − (texturas + RT + tiles + internos)`.
- **Aplicação:** um tick de 500 ms fora de `Host::submit` publica os tetos em atômicos. Com o árbitro ligado, `card_limits()` (`shadow.rs:357`) e `window_card_most()` (`shadow.rs:635`) passam a consultá-los; desligado, continua o `OnceLock` de hoje.
- **Prioridade:** generalize `hot()` (`host.rs:508`) em `set_priority(class)`:
  - `HIGH` para cópias no card, janelas, render targets e internos;
  - `NORMAL` para texturas e tiles;
  - em heaps de pool, uma classe por heap (heap misto → `NORMAL`).
- **Fora do escopo** (registre `shortcut:`): migrar uma cópia **viva** do sistema para o card. A VA de GPU está em descritores; nesta entrega muda só a admissão de cópias e janelas criadas ou recriadas.
  - Se o caminho de "late window card side" (commit `f604c6ff`, #1756) permitir um lado tardio de janela sem trocar VA, use-o para janelas quentes.

### Invariantes
1. Colocação e retenção não mudam conteúdo: o oráculo `VICTORY_UPCOPY_CHECK=1` (`host/upcheck.rs:33`) passa com o árbitro ligado.
2. Nada referenciado por flight é liberado antes da fence: use `host::retire` (`host.rs:800`) e a aposentadoria de slots (`descriptor/host.rs:4799`).
3. Nenhuma chamada bloqueante de residência no thread de submissão (`MakeResident` síncrono é proibido ali; use o `EnqueueMakeResident` existente, `host.rs:535-580`).
4. O tick e a linha de memória nunca seguram lock que `Host::submit`, o relay ou as threads de lista esperem.
5. Com `VICTORY_VRAM_ARBITER` desligado, o comportamento é **idêntico** ao atual. Só a linha de E1 aparece a mais. O teste `card_limits_scale_with_local_vram_budget` (`shadow.rs:9335`) passa sem modificação.
6. Nenhum trabalho do título é cortado: as contagens de draws, dispatches e programas recusados ficam iguais com o árbitro ligado e desligado.

### Erros
- `QueryVideoMemoryInfo` falhou → a política congela nos padrões e avisa uma vez.
- `SetResidencyPriority` falhou → conta e avisa a cada 1.000 (como `HOT[1]`).
- Criação reservada falhou → o fallback atual ("both or neither", `resource.rs`).
- Staging descartado e depois pedido → refazer como hoje (é o caminho de textura nova); conte na linha.

### Testes (passam num runner sem GPU, sem título)
- `decide`: sem calor não sobe; dentro da histerese não sobe; headroom negativo sustentado desce; espera crescente depois de oscilar; nunca passa do teto; monotônico no orçamento. Nomes no estilo da casa (`a_full_card_raises_no_cap`).
- `levels_wanted`: 8 / 10,3 / 12 / 16 GiB × (`auto`, `0`, `1`, ausente) × árbitro ligado/desligado. Desligado, a tabela é igual à de hoje.
- Livro-razão: "sem categoria" nunca negativo; somas consistentes com pools fictícios.
- EWMA do calor: convergência e zeramento no present.
- Staging: o descarte depois do upload limpo e a reconstrução numa escrita nova, num teste de host que retorna cedo quando `host()` é `None`.
- No rig, uma vez: o teste ignorado `levels_on_demand_on_the_card` (`tiles.rs`) com `VICTORY_TILES_TEST_CARD=1`.

### Validação no rig (curta: o desenvolvedor não fará campanha)
1. **Uma partida com `--set VICTORY_VRAM_ARBITER=0` e uma com `=1`,** no mesmo save e no mesmo ponto: 2 minutos a pé e 2 minutos de carro, perfil fixo (o mesmo nas duas), FG desligado. A linha de E1 e as linhas de frame do log bastam.
2. **Só repetir o par se** a diferença de frame ficar dentro de ±5%.
3. **Comparar:**
   - commit e privado do processo;
   - a parte da ponte e a parte "sem categoria";
   - VRAM local contra o orçamento;
   - não local;
   - G (o clock do card, não a linha "on the GPU");
   - mediana e P95 do frame, a pé e no carro.
   - `scripts/m0r-summary.ps1` lê esse log.

### Sucesso
- **Commit do processo −3 GB ou mais**, e a parte da ponte com queda equivalente (E3).
- **VRAM local ≤ orçamento − 2%** e não local menor (E2 + E4).
- G a pé −3 ms ou mais, **ou** slow mode visivelmente menor no carro (frames > 50 ms −30%).
- Nenhuma textura faltando ou borrada parada por mais de 10 s (comparação visual no mesmo ponto); sem `DEVICE_REMOVED`; P99 sem piora acima de 10%.

### Regressão (qualquer item reverte o padrão)
- Uso local acima do orçamento por mais de 5 s (thrash).
- Pop-in persistente.
- `UpdateTileMappings` > 1 ms/frame no carro (`tiles::STATS`).
- Staging refeito em loop (contador da linha subindo sem parar).
- Falha do upcheck.
- C (thread de submissão) +1 ms.

### Rollback
`VICTORY_VRAM_ARBITER=0` (o padrão) restaura tudo, exceto a linha de E1, que sai com `VICTORY_MEMORY_LINE=0`. Não há estado persistente nem mudança de cache: o tradutor não é tocado.

### Antes de cada commit
- `cargo clippy --workspace --all-targets --locked -- -D warnings`;
- o mesmo com `--all-features`;
- `cargo test --workspace --locked`;
- `cargo xtask policy --staged`.

Não coloque o switch no F1 antes de aceito.

## Resultado da primeira execu??o do V1 (29/11/2026)

**O ?rbitro permanece desligado por padr?o.** A execu??o com
`VICTORY_VRAM_ARBITER=1` carregou o mundo na RTX 4070 em Series S, com
frame generation desligado. A compara??o abaixo usa as medianas das
amostras a partir de 2.000 draws/frame (44 com o ?rbitro desligado e 20
com ele ligado). As sess?es n?o repetiram o mesmo percurso, portanto os
n?meros n?o isolam o efeito de cada mudan?a.

| Mediana | ?rbitro desligado | ?rbitro ligado |
|---|---:|---:|
| FPS | 9,2 | 8,15 |
| Commit do processo | 22,7 GiB | 26,8 GiB |
| VRAM local usada | 7,4 GiB | 9,7 GiB |
| Uso DXGI n?o local | 7,0 GiB | 8,6 GiB |
| Janelas retidas | 4,35 GiB | 4,39 GiB |
| Estoque de buffers antecipados na RAM | 208 MiB | 38 MiB |

- **E1.** O cruzamento entre o mapa e os endere?os mapeados vinculou
  3.708 MiB dos blocos privados de 6 MiB ?s janelas e 46 MiB a upload.
  Na mesma amostra, 13.716 MiB privados do host ficaram sem v?nculo com
  os pools rastreados. A meta de atribui??o continua pendente.
- **E2.** Os n?veis sob demanda foram ativados. O ?ltimo contador registrou
  315 uploads que deixaram um n?vel solicitado sem tiles. O log n?o
  estabelece por quanto tempo um n?vel ficou indispon?vel.
- **E3 (`52ee6a45`).** O estoque antecipado caiu 170 MiB. As janelas
  retidas ficaram pr?ximas nos dois logs. O staging continua sujeito ?
  libera??o por ociosidade porque o caminho de atualiza??o ainda usa os
  metadados da entrada de staging.
- **E4 (`e84bbdff`).** Os tetos usam o calor agregado por classe e se
  aplicam a novas admiss?es. A meta de reduzir o commit em pelo menos
  3 GB n?o foi atingida e a execu??o n?o demonstrou melhora geral.

Logs locais das sess?es de refer?ncia e de teste, respectivamente,
`victory-nvidia-play-20261129-144906-9220.log` e
`victory-nvidia-play-20261129-152007-27084.log`, sob
`%LOCALAPPDATA%/victory/logs`.
