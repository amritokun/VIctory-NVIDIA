# 02 — Auditoria independente dos quatro estudos

Metodologia: em cada proposta verifiquei (1) se a evidência citada é do projeto externo ou do relatório da 4070, (2) qual é o algoritmo, (3) onde fica o equivalente no HEAD, (4) se já existe, (5) se é superior, (6) incompatibilidades, (7) risco, (8) dependências, (9) se o ganho é transferível e (10) a classificação. **Não reverifiquei os repositórios externos.** O desenvolvedor restringiu a base a este repositório, então a evidência externa é tomada como *citação dos pesquisadores* e o peso dela foi reduzido. Ganhos de outros jogos ou plataformas nunca são transferidos como número.

Avaliação geral, em uma linha por estudo:

| Estudo | Qualidade | Maior contribuição | Maior falha |
|---|---|---|---|
| R8-A01 (HeyListen, ReLink) | Alta em rigor de invariantes | Separar *prova de limpeza* de *propriedade*; dívida esparsa com token de fence submetida; trim de residência com histerese (ReLink `mirror_trim`) | Trata residência como 3º item e não liga o "slow mode" ao barramento. Hash por chunk de 256 B (TICK-048) é uma solução de **Vulkan/replay**, com custo de varredura que o VIctory já evita |
| R8-A02 (TotK, Liberty Android, Pro Max) | Boa | Distinguir paralelismo existente de efetivo; plano por lista construído durante a gravação | Não quantifica o que sai do lock. PGO é tratado de passagem, sem notar que o perfil release **não tem LTO** |
| R8-A03 (NativeXRenderer, Resistance, Unleashed) | Média | Reforça que não há passe inteiro descartável e que é preciso consumir a versão de host antes de materializar | Propostas genéricas (memo de descritores/constantes) que o VIctory em boa parte já tem; nenhuma estimativa |
| R8-A04 (VKD3D-Proton, DXIL-SPIRV, shadPS4, DXVK) | Alta em GPU/shader | Prova formal para dividir wave64 em metades; patch de EI só quando a assinatura difere; separar build de AS do consumo | Prioriza wave64 e mesh, cuja exposição é alta mas cujo ganho histórico foi nulo (212 barreiras necessárias). Ignora a colocação |

**Lacuna comum aos quatro (e à R0–R7):** nenhum usa a evidência *local* na mesma classe de placa (`shadow.rs:284-292`, `:651-656`, `tiles.rs:46-51`, `host.rs:494-505`) de que **a colocação em VRAM decide o tempo de GPU por fatores de 10–200×** numa placa de 12 GB. Todos tratam o tempo "do título" como fixo e o "slow mode" como mistério isolado.

---

## R8-A01 — Memória e coerência (HeyListen, Project ReLink)

| # | Proposta | Equivalente no HEAD | Já existe? | Superior? | Risco | Transferível? | Classe |
|---|---|---|---|---|---|---|---|
| A01.1 | Writeback diferencial por vetor antes do READBACK (`wbd_split`) | Compare por peça de 64 KiB na GPU + `card_merge` byte a byte (`shadow.rs:259-270`) | Sim, por peça | Não. O VIctory já só busca as peças alteradas. Diferencial mais fino precisa de compute extra | Alto (stores CPU vizinhos) | Ganho em bytes D→H pequeno; o relay já está fora do caminho crítico (RTX 5080: 1–2 ms) | **Redundante** |
| A01.2 | Hash por chunk de 256 B produzido na captura (TICK-048/060) | `changed_runs` compara bytes só nas páginas que o watch marcou; não há hash na captura | Parcial | Não para o VIctory: não há "captura de página" a reaproveitar; o write watch já diz quais páginas mudaram | Médio | Não. É uma economia de *replay*. TICK-060 mostra a tensão: −4 ms de pre-sync, +29 MB de bytes | **Rejeitado** (doc 12) |
| A01.3 | Memoizar a prova de limpeza por época/intervalo (R1) | `nothing_new` + `WRITTEN_EPOCHS` lock-free (`watch.rs:292`) já são memoização por época de página | **Já implementado** no caso comum | — | — | — | **Já implementado**, mas o *fallback* em bloco por `pending` (`shadow.rs:6252`) não está. Esse fallback vira **Adaptar** dentro de C2 |
| A01.4 | Placement por classe e comparação GPU_UPLOAD | `host/send.rs` `on_card()` (`:190-205`), `wc_bar_allowed` | Sim, desligado com motivo medido (CPU de 3 → 8–9 ms) | A classificação é superior à chave global | Médio | Sim, como método | **Adaptar** (U1) |
| A01.5 | Adiamento seletivo / readback sob demanda (ReLink `wb_put_off`) | Relay ansioso; sem dívida | Não | Talvez para a classe "só GPU lê" | Alto (visibilidade, faults de kernel, `docs/unified-memory-audit.md` §3.5) | Só CPU fora do caminho crítico (relay já em thread própria); o PR 3118 deu resultado **nulo** (1,7–2×) | **Investigar**, baixa prioridade |
| A01.6 | Trim de residência com histerese (`mirrors_trim`, `mirror_trim.h`) | `shadow.rs::window_trim`, `let_go_idle`; nenhuma prioridade de residência | Parcial | **Sim**: troca o raciocínio por limite estático por benefício medido com histerese | Médio (realocar com dívida) | Sim como algoritmo | **Adaptar → incorporado em V1** |
| A01.7 | Cache de texturas por identidade/geração | `texture.rs` fingerprints; staging retido de 2 a 10 s | Sim | Não | — | — | **Já implementado** |
| A01.8 | Import em chunks de 4 MB contra stutter (ReLink b37bdc1) | Janelas de 4 MiB (`shadow.rs::named_window`) | Sim | — | — | — | **Já implementado** |
| A01.9 | Occlusion queries com contagem real | `list.rs::resolve_queries` publica visível | — | Muda a carga do título (o que é desenhado): reduzir trabalho por resultado de query correto é legítimo, mas o contrato do título precisa ser provado | Alto | Indefinido | **Investigar** (fora das ondas) |

**Alternativas à V2 (seção final do A01):** concordo com o diagnóstico (fallback decidido por página, legado executado em dobro, cobertura de 0,05–0,44%). Discordo da prioridade: a dívida esparsa (R4) não ataca o gargalo binding. O relay já está fora do caminho crítico, e o custo dominante de coerência é a **verificação no thread serial**, não o readback.

## R8-A02 — Paralelismo e submissão (TotK, Liberty Android, Pro Max)

| # | Proposta | Equivalente no HEAD | Já existe? | Risco | Transferível? | Classe |
|---|---|---|---|---|---|---|
| A02.1 | Plano/resumo por lista construído enquanto os chunks chegam | `Step` (`host.rs:3735`) + 5–6 passadas por submissão (`blocked_by`, `copy_spans`, `refresh_front`, `run_deferred`, `declared_writes`, `joinable`; `docs/unified-memory-audit.md` §4.3.5) | Não | Médio (resumo obsoleto se um efeito opaco intervier) | Sim: o mecanismo é independente de plataforma | **Implementar** (C1) |
| A02.2 | Gravação paralela por chunk dentro de uma lista (TotK `vk_exec_record`) | Thin paraleliza entre listas | Parcial | Alto (predicação, queries, UAV, barreiras partidas) | O ganho é na gravação, que não é o gargalo | **Rejeitado** por ora |
| A02.3 | Backpressure por dependência / prefixo elegível | `room`, limites de 64 submissões e 1 present (`queue/behind.rs`) | Sim | — | — | **Já implementado**. A versão "por dependência" fica dentro de C3 |
| A02.4 | Reciclagem com lifetime por fence (Android `NativeCommandPool`) | `list::recycle`, pools de send e de upload | Sim | — | — | **Já implementado** |
| A02.5 | Snapshot de constantes limitado ao uso do shader (`NativeConstantUploadPrefix`) | Root CBV sem tamanho → 64 KiB conservador (`draw.rs`); `port_cbv.rs` | Não | Alto (subestimar leitura dinâmica) | Sim, como contrato tradutor→runtime | **Investigar** (depende de metadados do tradutor; ver cruzamento X3 no doc 03) |
| A02.6 | Memo de bindings entre draws | `State::bind`, `SameEntry`, `SharedTables` (`draw.rs:2627`) | Parcial | Médio | Afeta as threads de lista, não o thread de submissão | **Adaptar**, baixa prioridade |
| A02.7 | PGO/LTO da ponte Rust | `[profile.release]` só tem `debug = "line-tables-only"` (`Cargo.toml:72-73`): **sem LTO, codegen-units padrão** | Não | Baixo | Sim. Ganho genérico de compilador, sem semântica | **Implementar** (C0). Esta classificação é minha; o A02 a deixou como "follow-up" |

**Erro de framing do A02:** a meta "preparação < 30 ms" não está ligada ao gargalo da GPU. O próprio relatório mostra que cortar só CPU não move FPS ("Cutting only CPU moves the wait to the GPU", §3). Toda proposta do A02 tem ganho de FPS **zero** até a GPU cair.

## R8-A03 — Renderer nativo (NativeXRenderer, Resistance, Unleashed)

| # | Proposta | Equivalente no HEAD | Classe | Motivo |
|---|---|---|---|---|
| A03.1 | Consumir a versão de host antes de materializar (cópia de duas pernas) | `card_steps::copied_reads`, encaminhamento (`host/card_steps.rs:496`, `:1036`) | **Adaptar** (dentro de H1) | Elimina pernas intermediárias. Frequência desconhecida |
| A03.2 | Transferir só intervalos alterados com prova de versão | `copy_stale`/`changed_runs` já fazem diff por bytes; `send.rs` empacota runs e scatter | **Já implementado** em parte. O restante vai para **U1** | O relatório fala em "blocos inteiros de 64 KiB", mas o código do HEAD não confirma isso para refreshes de memória vigiada. Os grandes candidatos são memória **não vigiada** (cópia inteira, `shadow.rs:6385-6395`) e recursos frios |
| A03.3 | Clamps em lote depois do produtor | `indirect::bound_ahead`, `open_batch` | **Adaptar** (H1) | O hoisting local deu zero cobertura. Só serve com prova de produtor numa submissão anterior |
| A03.4 | Sincronização auxiliar no menor escopo | Prefetch já foi estreitado para o buffer de flags | **Adaptar** (H1) | Ganho incremental |
| A03.5 | Memo de descritores por geração | `draw::tables`, slot generations | **Já implementado** em parte | Threads de lista |
| A03.6 | Memo de constantes / uploads imutáveis | `draw::set_constants` acumula | **Redundante** | Sem evidência de custo |
| A03.7 | Canonicalizar PSO / prewarm | `pipeline/library.rs`, `victory warm` | **Já implementado** | Afeta caudas |
| A03.8 | Especializar shader por invariantes provados | `bitcode/opt.rs` | **Investigar** (S2) | Só com tempo ativo comprovado |
| A03.9 | Reconstruir operação semântica nativa | `list::resolve`, `draw::rectangles` | **Investigar** | Nenhum candidato concreto no Series |

## R8-A04 — Engenharia gráfica avançada (VKD3D-Proton, DXIL-SPIRV, shadPS4, DXVK)

| # | Proposta | Classe | Motivo |
|---|---|---|---|
| A04.1 | Upload por região de autoridade com geração física | **Adaptar** (U1) | Correto como direção. A dependência de autoridade (R4) não é necessária para a primeira fase: a prova de dirty do write watch basta |
| A04.2 | Agrupar compare/hash/copy privados por primeiro consumo | **Implementar** (H1) | Os helpers são trabalho 100% artificial; houve histórico de ganho (548 → 96 dispatches) |
| A04.3 | Provar localidade de metade e baixar shuffles para warp nativo | **Investigar** (S2) | A auditoria de 227 shaders achou 212 barreiras necessárias, e as conservadoras deram ganho nulo. O teto de ~1–3 ms é do próprio relatório |
| A04.4 | Consolidar fases de scratch / pares folded | **Investigar** (S2) | Idem. `fold.rs` existe (`docs/wave64-folded.md`) |
| A04.5 | Footprints certificados para remover dependências internas | **Investigar** (X1 no doc 03) | Exige metadados do tradutor que ainda não existem |
| A04.6 | Pular o patch de EI quando assinatura e bytes coincidem | **Implementar** (H1) | Remove dispatch auxiliar **e** troca de subcanal (≥ 4,4 µs cada). É o melhor item do A04 com prova local |
| A04.7 | Forwarding de CBV / faixa de VGPR | **Investigar** (S2) | Sem dados de spill |
| A04.8 | Ligação mesh/PS e payload | **Investigar** | 86% do peso de mesh está em espera; otimizar o shader não move o frame |
| A04.9 | Build de AS separado do consumo | **Investigar** | O estado do RT no perfil da 4070 é desconhecido |
| A04.10 | Máscaras de binding ativo, épocas, subalocação por ticket | **Adaptar**, baixa prioridade | Threads de lista |

**Nota sobre wave64:** A04 e R0–R7 tratam as recusas wave32 como desempenho. São **correção**: o trabalho é descartado ("their work is dropped"). Consertá-las **aumenta** o tempo de GPU. Toda baseline que mede FPS com programas recusados mede uma carga menor que a do console. Isso é exatamente o "ganho falso por omissão de trabalho" que o prompt proíbe. Por isso S1 (recusas) entra antes de qualquer otimização S2, e o seu custo entra no orçamento como **débito** (doc 06).

## Estudo Liberty (complemento do A02)

R8.1 (resumo ordenado) = A02.1 → **Implementar (C1)**. R8.2 (memo de binding) = A02.6. R8.3 (constantes por footprint) = A02.5. R8.4 (transporte compacto) → **Redundante** com thin. R8.5 (preparar corridas estáveis) → **Investigar**. Os ganhos do Android (32 → 17 ms por thread) são do renderer GTA IV/Adreno e **não são transferíveis como número**.
