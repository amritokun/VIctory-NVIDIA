# 12 — Propostas rejeitadas, com motivo

Rejeitar aqui significa "não entra nas ondas com a evidência atual". Cada item diz o que o traria de volta.

| Proposta | Origem | Motivo da rejeição | O que reabriria |
|---|---|---|---|
| Autoridade por página (V2) como projetado | Relatório §7 | Regressão medida de 45 para 120–135 ms; cobertura de 0,05–0,44%; o legado executado em dobro. O código nem está no HEAD. **Substituída por C2**, que decide a rota por shadow antes de qualquer trabalho granular e nunca executa o caminho antigo num shadow Evented | Nenhuma: C2 é a reformulação |
| Hash por chunk de 256 B na captura (TICK-048/060) | A01.2 | É economia de replay Vulkan. O VIctory já sabe as páginas escritas pelo write watch e compara bytes só nelas. O próprio TICK-060 mostra a troca CPU↔bytes | Medição mostrando que `changed_runs` domina o custo dos refreshes |
| Writeback diferencial por vetor | A01.1 | Redundante com o compare por peça de 64 KiB + `card_merge`. O relay já está fora do caminho crítico | Relay no caminho crítico depois das ondas de CPU |
| Lazy copy-back / readback sob demanda | A01.5, PR 3118 | Nulo em outro tree (1,7–2× o custo eager). Faltam hooks de leitura do kernel (auditoria §3.5). Economiza núcleos, não frame | Contagem de leituras (read watch) mostrando > 50% de bytes buscados nunca lidos **e** relay no caminho crítico |
| Gravação paralela dentro de uma lista | A02.2 | As threads de lista não são o gargalo serial | T1 resolvido e listas ainda atrasando o submit |
| Estreitar ou pular barreiras do título | Relatório §5.4/§10 | ~95% reais; a tradução completa custou ~8 fps | — |
| Filas do título em paralelo (compute assíncrono) | Relatório §5.4 | ~90% numa fila; `two_queues.rs` mostra os bloqueios de tipo de lista | Nova captura com a fila secundária > 25% do G |
| Fila COPY dedicada para uploads | Relatório §5.6 | Deixou todo passe 2× mais lento. Coerente com H-BUS | Link x16 **e** H-BUS refutada |
| GPU_UPLOAD global (`SEND_BAR`) | `host/send.rs:190-205` | Move ~5 ms da GPU para a CPU | Só por classe (U1), quando G > C + 3 ms |
| Zero-copy / in place universal | Relatório §10, PR 3102 | Em placa discreta, cada leitura de shader cruza o barramento: o oposto de V1 | — |
| Hoisting local de clamps | Relatório §5.6 | Cobertura zero medida. Substituído pela fase única para produtores **de submissões anteriores** (H1) | — |
| Otimizar o código dos mesh shaders | A04.8 | 86% do peso em espera; o tamanho do DXIL não mede custo | Captura mostrando SM ativo alto nos passes de mesh |
| Baratear chamadas de ExecuteIndirect | Relatório §5.5 | ~33 µs para 3.400 chamadas | — |
| Reduzir resolução, texturas ou população | Liberty, relatório §10 | Proibido pela meta (carga artificial) e sem efeito medido | — |
| Frame generation | — | Proibido pela meta | — |
| Precisão ou aproximações de shader (FP64 → FP32, discard por clip) | A04 shadPS4 | Muda resultados | Prova de equivalência por opcode |
| Recompilar o código do título / PGO do título | A02/Liberty | O título já é x86-64 nativo; nada indica gargalo nele | — |
| Occlusion com contagem real para cortar draws | A01.9 | Muda o que é desenhado. O contrato do título não está provado | Prova de que o título consome a query para decidir draws, com um resultado de console de referência |
| Snapshot de constantes por footprint do tradutor | A02.5 / Liberty R8.3 / X1 | Ganho não medido e risco de subestimar leitura dinâmica | Medição de bytes de CBV conservadores (64 KiB) relevante no upload depois de U1 |
| Cache persistente de transcodificação de textura (BC7C) | A01 §5 | Ensaio original rejeitado pelo próprio HL (~3 ms por leitura); não há ASTC aqui | — |
