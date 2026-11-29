# 11 — Propostas postergadas ou rejeitadas

"Postergada" quer dizer fora do roadmap ativo, com uma condição de reabertura. "Rejeitada" quer dizer que existe evidência contra.

## Rejeitadas (evidência contra)

| Proposta | Origem | Evidência contra | Reabertura |
|---|---|---|---|
| Autoridade por página (V2) como projetada | Relatório §7 | 45 → 120–135 ms; cobertura 0,05–0,44% | Nenhuma: A06 é a reformulação |
| Zero-copy / in-place universal em placa discreta | Relatório §10 | A GPU passa a esperar leitura PCIe | — |
| COPY dedicada para uploads | Relatório §5.6 | Todo passe 2× | Link x16 **e** A01 mostrando que a contenção foi resolvida |
| Estreitar barreiras do título / semântica completa | Relatório §5.4 | ~95% reais; −8 fps | — |
| Filas do título em paralelo | Relatório §5.4 | ~90% numa fila | Fila secundária > 25% do G numa captura nova |
| ExecuteIndirect mais barato por chamada | Relatório §5.5 | ~33 µs por 3.400 chamadas | — |
| Hoisting local de clamps | Relatório §5.6 | Cobertura zero | Substituído pela fase única para produtores de submissões anteriores (A12) |
| GPU_UPLOAD global (`SEND_BAR`) | `host/send.rs:190-205` | Move ~5 ms da GPU para a CPU | Só por classe (A13), com a GPU limitando |
| `CARD_AWAKE` | `play.rs:65` | 19,0 → 17,4 fps | — |
| Hash por chunk na captura (TICK-048/060) | A01.2 | Técnica de replay Vulkan; o write watch já delimita | `changed_runs` dominando o custo dos refreshes |
| Reduzir resolução, qualidade ou população | Liberty, relatório §10 | Sem efeito medido e proibido pela meta | — |
| Frame generation para a meta | — | Proibida pela meta | — |
| Aproximações de shader | A04 (shadPS4) | Mudam o resultado | Prova de equivalência por opcode |
| Recompilar ou aplicar PGO ao código do título | A02, Liberty | O título já é x86-64 nativo | — |

## Postergadas (sem evidência suficiente ou com risco maior que o retorno)

| Proposta | Origem | Motivo | Reabertura |
|---|---|---|---|
| **Replay D3D12.X completo (R16)** | R16 | O replay host já cobre a GPU; as PRs de CPU usam `VICTORY_AB` ao vivo | Uma PR de CPU precisar de A/B reprodutível sem o jogo **e** o A/B ao vivo falhar por variância |
| **GPU offloading em geral** | R12 | 0–2 ms de serviço transferível; o Fill de CBV pertence a A04 | CPU crítica no G2 com A04–A06 esgotados **e** folga de GPU ≥ 10 ms no replay |
| Tabela de VA/descritores residente na GPU | R12 | Cria dependência GPU→CPU; sem medida | Argumentos produzidos na GPU com lookup CPU realmente removível |
| Compare/fetch compacto na GPU | R12 #5 | Pessimista −1,5 ms; o relay já está fora do caminho | O relay voltar ao caminho crítico |
| Helpers na fila COMPUTE assíncrona | R12 | Custo de sincronização; histórico de handoffs ruins | Captura mostrando janela útil de overlap ≥ 2 ms |
| Lazy copy-back / dívida esparsa (R4) | A01.5, R0–R7 R4 | Nulo em outro tree; o relay já está fora do caminho crítico | Leituras CPU medidas < 50% dos bytes buscados **e** relay no caminho |
| Writeback diferencial por vetor | A01.1 | Redundante com compare por peça + `card_merge` | — |
| Snapshot de constantes por footprint do tradutor | A02.5, R8.3, X1 | Risco de subestimar leitura dinâmica; ganho não medido | Bytes de CBV conservadores (64 KiB) relevantes depois de A13 |
| Gravação paralela dentro de uma lista | A02.2 | As threads de lista não são o gargalo | A18 resolvido e listas ainda atrasando o submit |
| Memo de bindings entre draws | A02.6, R8.2, A04 #10 | Afeta as threads de lista, não o submit serial | Gravação no caminho crítico |
| Occlusion com contagem real | A01.9 | Muda o que é desenhado | Prova de que o título consome a query |
| Otimizar código de mesh shaders | A04 #8 | 86% em espera | Replay mostrando SM ativo alto nos passes de mesh |
| AS/RT builder (BVH) | A04 #9 | RT desligado no perfil (`BVH_MISS`) | Meta incluir RT |
| Cache persistente de transcodificação de textura | A01 §5 | Sem ASTC aqui; rejeitado pelo próprio HL | — |
| PGO da ponte | A02.7 | Antes, LTO (A07) e cenas de treino independentes | A07 aceito, no G2 |
| Gate bloqueante de PSO no loading (Z7) | R11 | Precisa de um sinal confiável de fase | Z3 estável |
| Levels on demand / `POOL_SMALL` / `SAMPLED_EVICT` religados | E2, `play.rs` | Flicker de folhagem | A03 resolvido |
| Rebaixar o limiar de cópias no card abaixo de 0,5 MiB | `shadow.rs` | Já ajustado por medição (5070 Ti) | — |
