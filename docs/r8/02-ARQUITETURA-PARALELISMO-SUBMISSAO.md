# R8-A02 — Arquitetura gráfica, paralelismo e submissão

**HEAD do VIctory-NVIDIA:** `6ce37af5d22b090f006e9b1a52ed343b9c6a5365`. Análise estática. Os números da RTX 4070 pertencem às capturas históricas, e o efeito líquido das rotas deste HEAD permanece sem medição.

## Diagnóstico

O VIctory tem paralelismo CPU real entre listas distintas em thin e entre cópias independentes no refresh largo. O heap pass também pode avançar em paralelo com a gravação. A lane assíncrona muda o executor da preparação, que ainda converge no guard de submissão. Ela só encurta a alimentação da GPU se liberar trabalho útil a montante ou permitir sobrepor preparação ao trabalho anterior. O último tradutor, o join de aside, os hazards de memória e a espera por espaço podem consumir a folga. O código comprova concorrência possível e restrições. A configuração, os overlaps efetivos e sua contribuição em milissegundos exigem uma timeline.

## Fontes e revisões

| Projeto | Documentos e código original |
|---|---|
| TotK PC Recomp | Commit `889da4e742729f9d810d0e6cafd20884b11e566b`. [Arquitetura gráfica](https://github.com/valentderah/totk-pc-recomp/blob/889da4e742729f9d810d0e6cafd20884b11e566b/docs/architecture.md), [vk_exec.c](https://github.com/valentderah/totk-pc-recomp/blob/889da4e742729f9d810d0e6cafd20884b11e566b/runtime/vk_exec.c), [PGO](https://github.com/valentderah/totk-pc-recomp/blob/889da4e742729f9d810d0e6cafd20884b11e566b/docs/pgo.md). |
| LibertyRecompAndroid | Commit `bc5e88607636a96f7c4ab6244b6f96e215fc384d`. [PORTING, seção Renderer CPU rewrite](https://github.com/niezov/LibertyRecompAndroid/blob/bc5e88607636a96f7c4ab6244b6f96e215fc384d/docs/android/PORTING.md), [Shader pipeline](https://github.com/niezov/LibertyRecompAndroid/blob/bc5e88607636a96f7c4ab6244b6f96e215fc384d/docs/SHADER_PIPELINE.md), [graphics_system.cpp](https://github.com/niezov/LibertyRecompAndroid/blob/bc5e88607636a96f7c4ab6244b6f96e215fc384d/glue/rexglue-sdk-main/src/graphics/gta4_native/graphics_system.cpp), [native_owned_commands.h](https://github.com/niezov/LibertyRecompAndroid/blob/bc5e88607636a96f7c4ab6244b6f96e215fc384d/glue/rexglue-sdk-main/src/graphics/gta4_native/native_owned_commands.h). O recorte é a rota GTA IV native do ReXGlue vendorizado. |
| Liberty Pro Max | Commit `ea436ae404d9a4ea5cee10af29c562ba33b5a751`. [Build e benchmarks](https://github.com/Awis13/liberty-pro-max/blob/ea436ae404d9a4ea5cee10af29c562ba33b5a751/docs/building.md), [opções](https://github.com/Awis13/liberty-pro-max/blob/ea436ae404d9a4ea5cee10af29c562ba33b5a751/docs/fixes-and-options.md), [X86RECOMP](https://github.com/Awis13/liberty-pro-max/blob/ea436ae404d9a4ea5cee10af29c562ba33b5a751/X86RECOMP), [backend Metal no pin 94d677c](https://github.com/Awis13/x86recomp/blob/94d677cb5347886ca95f2a0b63f505468d90b2ab/src/runtime/gfx/metal_device.mm), [pgo.sh](https://github.com/Awis13/liberty-pro-max/blob/ea436ae404d9a4ea5cee10af29c562ba33b5a751/tools/pgo.sh). |
| VIctory | [Arquitetura](../architecture.md), [relatório RTX 4070](../findings-rtx4070.md), [roadmap R0–R7](../research/rtx4070-30fps/10-ROADMAP-IMPLEMENTACAO.md), [orçamento](../research/rtx4070-30fps/09-ORCAMENTO-30FPS.md). |

## Fluxos comparados

```mermaid
flowchart LR
  subgraph T["TotK · NVN / Vulkan"]
    T1["Stream NVN"] --> T2["Replay no submit ou fila assíncrona"]
    T2 --> T3["Scan sequencial e estados iniciais"]
    T3 --> T4["Gravação por chunks, opcional"]
    T4 --> T5["Submit em ordem"]
  end
  subgraph A["Liberty Android · ReXGlue / Vulkan"]
    A1["Hooks e NativeCommand"] --> A2["Worker monta frame"]
    A2 --> A3["GtaRecorder grava e submete"]
    A2 --> A4["Retirada CPU em background"]
    A3 --> A5["Conclusão GPU libera slot"]
  end
  subgraph M["Liberty Pro Max · x86recomp / Metal"]
    M1["Captura Rec e arenas"] --> M2["EncoderMain"]
    M2 --> M3["Commit e present"]
    M3 --> M4["Conclusão devolve crédito"]
  end
  subgraph V["VIctory · D3D12.X / D3D12"]
    V1["Título"] --> V2["Thin: tradutores por lista"]
    V1 -->|"rota direta"| V3["HostList e Step"]
    V2 --> V3
    V3 --> V4["Direto ou lane behind"]
    V4 --> V5["Host::submit e joins"]
    V5 --> V6["Flight, fence e copy-back"]
  end
```

O TotK oferece divisão interna de uma submissão. Android e Pro Max demonstram sobreposição entre estágios com um gravador por rota descrita. Thin traduz listas distintas em paralelo, mantendo ordem dentro de cada gravação. As granularidades resolvem gargalos diferentes. A gravação paralela é compatível com execução GPU ordenada.

## Leitura direta do VIctory

| Código | Trabalho e fronteira |
|---|---|
| [queue.rs](../../crates/victory-gpu/src/queue.rs#L786) | `execute` encaminha para a rota selecionada. `submit_cut` e `submit_split` destacam grupos. Um corte só antecipa GPU se o prefixo estiver pronto e for legal enviá-lo antes. |
| [queue/behind.rs](../../crates/victory-gpu/src/queue/behind.rs#L292) | `Lane::serve` tem consumidor único, procura trabalho elegível e preserva ordem dentro de cada fila. `Job::Lists` depende dos back lists thin e é expandido em jobs de envio. `settle` pode aguardar gravações. `room` devolve pressão ao produtor. Defaults de 64 submissões e um present pendente são limites da fila CPU. Readbacks e operações de visibilidade imediata podem drenar. |
| [list/thin.rs](../../crates/victory-gpu/src/list/thin.rs#L291) | Stream de palavras e cópias dos argumentos imediatos. `Recording` reproduz em ordem num back list, com chunks publicados antes do Close. Pool `victory-list-*` processa várias gravações. A rota requer host e fila. A última gravação de um grupo pode segurá-lo, com sincronização adicional em caminhos especiais como bake. |
| [host.rs, Step](../../crates/victory-gpu/src/host.rs#L3735), [Host::submit](../../crates/victory-gpu/src/host.rs#L8649), [refresh largo](../../crates/victory-gpu/src/host.rs#L12719) | `Step` representa efeitos diferidos como Copy, Fill, Refresh, Run, GpuWrite e Texture. `submitted` protege preparação e coordenação de snapshots/writers compartilhados. Workers adiantam consultas de write-watch e heap. O batch paralelo de refreshes tem join. `Flight` liga envio, execução e retorno de dados. |
| [host/aside.rs](../../crates/victory-gpu/src/host/aside.rs#L17) | Um worker faz o heap pass. `Coming::wait` consome um resultado no Close ou no submit. A fila mpsc pode acumular trabalho. Mover o join muda quem espera e pode alterar o primeiro envio útil. |
| [draw.rs](../../crates/victory-gpu/src/draw.rs#L2627), [descriptor.rs](../../crates/victory-gpu/src/descriptor.rs#L1517), [descriptor/host.rs](../../crates/victory-gpu/src/descriptor/host.rs) | `State::bind` usa recursos do pipeline e contém deduplicação. `SameEntry` e `SharedTables` reaproveitam preparação. Geração, backing e heap do host são dimensões da identidade. Validade da tabela e atualidade dos bytes são obrigações distintas. |
| [shadow.rs](../../crates/victory-gpu/src/shadow.rs#L6186), [watch.rs](../../crates/victory-gpu/src/watch.rs) | `update`, `nothing_new` e `update_free` fazem provas de limpeza ou atualizações e merge. Trabalhos independentes podem avançar juntos. Alias, remap, GPU writers, Copy e Run limitam o reuso de provas e a antecipação. |

## Descobertas e propostas verificáveis

### Captura, representação intermediária e handoff

**Original.** TotK registra comandos NVN e os reproduz no submit. Android captura `NativeCommand` por `ValidateAndCopyCommand`, publica draws em lote por `PublishStagedDrawCommandsLocked`, monta no `RenderWorkerMain` e entrega por `SwapAssemblyFrame` ao `FrameRecorderMain`. O gravador libera o mutex antes de gravar e publicar. O Metal captura closures `Rec` em ordem para `EncoderMain`. Ver arquitetura TotK, `graphics_system.cpp` e backend Metal na tabela de fontes.

**Equivalente e adaptação.** Thin já é a representação dos argumentos de gravação. `Step` é a representação dos efeitos de memória da submissão. Enriquecer a fronteira existente com um plano por lista que retenha referências e descreva ordem, intervalos e versões. Montá-lo incrementalmente enquanto os chunks chegam. Manter efeitos opacos em `Run` na rota conservadora.

**Riscos, dependências e experimento.** Uma leitura cedo demais pode observar descritor ou memória diferente da versão vista pela GPU. Depende de R0/R1/R4/R7. Construir o plano primeiro em observação e comparar a sequência de efeitos e cobertura de intervalos com `Step`. Medir custo de publicação, alocação, revalidação e tempo restante sob o guard de submissão.

### Gravação paralela por lista ou chunk

**Original.** Em `vk_exec_record` do TotK, um scan ordenado guarda estado inicial por chunk e resolve dependências como uniforms inline, condições e posição de resolução de texturas. Chunks podem esperar o produtor de textura. DLSS introduz uma fronteira de join antes da avaliação e uma dependência dos consumidores do resultado. O caminho sequencial é o default documentado.

**Equivalente e adaptação.** Medir primeiro o último tradutor do grupo thin. Priorizar a gravação que libera o prefixo elegível. Avaliar divisão de uma lista longa apenas se a cauda continuar dominante, começando em fronteiras de listas já válidas e com allocators independentes. Reproduzir estado de entrada de cada parte e preservar ordem de execução.

**Riscos, dependências e experimento.** Predicação, queries, UAV, alias, barreiras partidas e efeitos de upscaling podem atravessar a divisão. Listas adicionais aumentam custo de driver e pressão de allocators. Depende de R0/R3. Comparar gravação serial, entre listas e por partição, medindo scan, desequilíbrio entre workers, joins, custos de emissão, primeira emissão e bolhas GPU. Conferir sequência de efeitos e estado final em relação à rota de referência.

### Sobreposição CPU/GPU, frames em voo e backpressure

**Original.** Android usa slots e `CompleteNativeFrameSlot` para associar reuso à conclusão GPU, além do handoff de montagem. Metal limita frames por semáforo sinalizado na conclusão. TotK limita a fila de replay e em certos readbacks espera o writer relevante. O frame-ahead do TotK usa proteções de memória e decisões específicas do título. Seu documento registra um benefício localizado e um relato de pacing irregular com GPU folgada.

**Equivalente e adaptação.** Behind, aside, tradutores, workers de shadow e relay já dividem papéis. Representar separadamente o limite de trabalho CPU, bytes retidos e flights GPU. Priorizar o prefixo necessário para abastecer a placa. Garantir progresso de completadores de fence e créditos. Se proveniência for suficiente, aguardar writer por intervalo incluindo copy-back, com drain conservador quando a dependência for ambígua.

**Riscos, dependências e experimento.** Limites maiores podem piorar latência e residência. Um produtor bloqueado por fila cheia pode ser o único capaz de publicar o signal que a libera. Evitar joins segurando locks de que completadores precisam. R0/R6 para avaliar fila e VRAM, R1/R4 para writer preciso. Medir ocupação e idade da fila, espera em joins, latência até display e GPU ociosa. Exercitar wait entre filas, readback imediato e reset ou shutdown com trabalho pendente. Distinguir present enfileirado, submissão GPU e conclusão real.

### Reciclagem e lifetime

**Original.** Android usa `NativeCommandPool` e `NativeCommandRetirer` para reciclar em posição e liberar lotes CPU. Metal escreve vértices, índices e constantes em arenas e prende seu reuso ao término GPU. A rota de geometria em memória compartilhada depende do contrato de visibilidade e lifetime do buffer.

**Equivalente e adaptação.** Thin recicla streams e back lists. `list::recycle`, `Batch::reused` e os pools de upload já amortizam alocações. Reaproveitar esses caminhos para o plano novo, com lifetime separado para metadados CPU, slot de descritor, allocator e upload.

**Riscos, dependências e experimento.** ABA de slot, reset antes do fence, capacidade retida e contenda nas listas livres. Coordenar R2/R6/R7. Contar alocações, bytes retidos, resets e momento de reuso. Exercitar gravação cancelada, GPU atrasada e pressão de memória. A aposentadoria CPU pode ocorrer quando seus consumidores acabam. O recurso GPU depende da fence correspondente.

### Snapshots de constantes e uploads por uso de shader

**Original.** Android usa `NativeConstantUploadPrefix` com `shader->upload_constant_bytes`, versões/snapshots, hash preguiçoso e anel preenchido pelo worker. TotK carrega páginas escritas dos mirrors e protege leitores em voo. Metal distingue preparação antecipável de uploads que precisam ficar na ordem de gravação. Ver `graphics_system.cpp`, arquitetura TotK e backend Metal.

**Equivalente e adaptação.** `draw.rs` consulta `t.used`, root constants e views. Root CBVs sem tamanho recorrem a um limite conservador de 64 KiB. Começar por CBV direto com endereçamento estático, agregando intervalos comprovados entre estágios para reduzir a cobertura de refresh e staging. Snapshot imediato para valores que a API captura no ato. Dados indiretos só podem ser congelados na fronteira de visibilidade correta. Conservar a cobertura atual com índice dinâmico sem limite comprovado, bindless desconhecido ou writer indeterminado.

**Riscos, dependências e experimento.** Branch divergente, alias e updates podem tornar o prefixo insuficiente. Diminuir bytes copiados tem contrato distinto de mudar o descritor e seu alinhamento. Depende de R1/R2/R4/R5/R7. Em comparação paralela, verificar bytes, registrar fallback e testar em trabalho futuro múltiplos estágios, remap e writes entre draws e submissões. Contar bytes examinados, copiados e enviados, além do tempo de validação.

### Deduplicação, cache de bindings e custo por draw

**Original.** O Android coalesce setters e bindings de vértice, reutiliza bindings preparados de draws recentes e remove walks ao derivar contagens e requisitos na montagem. Seu documento reporta cerca de 32 para 17 ms de CPU por thread nas vistas distantes mais pesadas para o conjunto de otimizações. A medida pertence àquele renderer e cenário.

**Equivalente e adaptação.** `State::bind`, `SameEntry` e `SharedTables` já aproveitam repetições. Usar resumos incrementais de heaps e slots alterados. Fast path local à lista para estado idempotente. Reusar preparação entre listas apenas com chave completa de geração do heap, versão dos slots, layout, tipo de pipeline e época de visibilidade. Verificar separadamente conteúdo, hazards e estado GPU. Começar por reduzir walks, sem reordenar draws.

**Riscos, dependências e experimento.** Identidade reaproveitada, tabela estável com bytes modificados e invalidação omitida na troca de root signature produzem corrupção. UAV e predicação têm efeitos que setters comuns não têm. Depende de R1/R3/R7. Medir calls por draw, hits, falsos candidatos, hashing, contenda e tempo em `bind`. Exercitar slots reciclados, troca de heap/layout e alteração de bytes com descritor estável.

### PGO e especialização

**Original.** TotK perfila código gerado e runtime. Android perfila a biblioteca do renderer. Pro Max usa `pgo.sh` no código levantado e documenta 58–69 para 71–83 FPS numa rua de benchmark com otimizações de compilação e matemática agrupadas.

**Equivalente e adaptação.** No VIctory, o título já é x86-64. O candidato é a ponte Rust, especialmente dispatcher thin, descriptorização, bind e rotas de shadow identificadas como quentes. Desenvolver fast paths somente para precondições comprovadas. A especialização de DXIL pertence à trilha R5.

**Riscos, dependências e experimento.** PGO pode enviesar o binário para cenas de treino, crescer código ou piorar caudas. Latência de memória e espera por locks limitam ganhos. Após R0, comparar LTO isolado e PGO incremental com cenas de treino e avaliação independentes. Verificar equivalência e contribuição exclusiva para o caminho crítico.

## Arquitetura-alvo

```mermaid
flowchart LR
  T["Thin captura argumentos e referências"] --> O["Sequência por fila e fronteiras de visibilidade"]
  O --> P["Planejar usos, versões e intervalos por lista"]
  P --> G["Gravação isolada em workers"]
  P --> U["Snapshots e preparação de uploads elegíveis"]
  G --> C["Commit ordenado: revalidar versões e hazards"]
  U --> C
  O --> C
  C --> Q["Enviar prefixo elegível"]
  C -->|"efeito opaco ou conflito incerto"| S["Rota conservadora atual"]
  S --> Q
  Q --> F["GPU, fence, copy-back e present"]
  F --> R["Retirada, arenas e créditos"]
  R --> O
```

Mover planejamento, consultas e gravação para fora do lock quando houver prova de independência. Em commit, validar backing físico, versões, sequência, producers e consumidores. Publicar fence observável somente após o ponto que ela representa. O completador deve poder avançar sem adquirir lock ou crédito retido por quem o espera. Definir ordem de locks, cancelamento e falha de worker. Por exemplo, `Coming::wait` consome o resultado uma vez. Se aside passar a produzir informação indispensável ao commit, distinguir vetor vazio válido do fallback atual de pânico antes de liberar o envio.

## Meta inferior a 30 ms

O relatório RTX 4070 registra preparação inicial de aproximadamente 50–55 ms e 39–50 ms após otimizações. Na faixa posterior, refresh aparece em 14–19 ms, 85–89% dos pedidos não copiam bytes, merge cai de 13,4 para 2,7–4,9 ms, consultas de write-watch ficam em cerca de 4,6 ms e cópias dentro da GPU aparecem com 6,4–7,8 ms. Os contadores podem se sobrepor. Em outra captura, o slow mode eleva a preparação a 120–135 ms. Frente a 50 ms, a meta exige mais de 20 ms de redução na mesma métrica. A faixa histórica posterior está 9–20 ms acima de 30 ms. O baseline do HEAD define o déficit real.

| Roadmap | Papel na investigação |
|---|---|
| R0 | Correlacionar frame, lista, job, fila, submit, fence e display. Separar serviço CPU, fila, join, lock, espera GPU e bolha. |
| R1 | Reduzir verificações e coalescer refreshes sob geração válida. Preservar observação de writes entre submissões. |
| R2 | Empacotar intervalos sujos e avaliar staging, PCIe e colocação. Testar benefícios CPU e GPU separadamente. |
| R3 | Dividir em fronteiras legais e eliminar dependências artificiais entre helpers quando comprovado. |
| R4 | Reduzir land e merge com ownership por intervalo. Deduplicar benefício imputado a R1. |
| R5 | Derivar limites conservadores de leitura e tratar custo DXIL separadamente. |
| R6 | Investigar slow mode, pressão de residência e custo de mais flights, em séries próprias. |
| R7 | Ampliar resumos de descritores e verificar interferência de PSO e I/O nos workers quentes. |

**Protocolo futuro.** Fixar cena, build, perfil de apresentação e estado de cache. Comparar operação estável e travessia com streaming. Replicar a métrica histórica e reconstruir o caminho crítico entre captura, primeiro/último envio e GPU. Reportar mediana, P95, latência até display, GPU ociosa, primeira emissão e frames únicos exibidos. Um worker de 8 ms que termina antes do consumidor pode ficar fora do caminho crítico. Um produtor que devolve 8 ms cedo e depois encontra os mesmos 8 ms na fila apenas deslocou a espera. Comparar candidatos isolados e combinados, com paridade de bytes e efeitos em alias, remap, writers, readback, bindless e geração de quadros. A meta de preparação não garante 30 FPS. Em uma captura histórica, draws e compute do título sozinhos ocuparam cerca de 41 ms, acima dos 33,33 ms de um frame a 30 FPS.

## Cinco intervenções mais promissoras

1. **Coalescer provas de limpeza por intervalo e época válida.** Priorizar o alto volume histórico de refreshes sem cópia e preservar invalidação por writers, alias e remap. R0/R1/R4.
2. **Preparar planos por lista antes do commit.** Reaproveitar thin e `Step` e medir quanto trabalho sai do lock sem reaparecer como revalidação ou join. R0/R1/R3/R7.
3. **Limitar snapshots e uploads de CBV aos usos demonstráveis.** Começar por endereçamento estático com alinhamento e fallback preservados. R1/R2/R4/R5.
4. **Incrementar resumos de heap e reutilizar preparação de bindings.** Estender os mecanismos existentes de geração e memoização, medindo o custo líquido por draw. R1/R7.
5. **Antecipar o prefixo elegível com backpressure por dependência.** Priorizar a última lista que libera envio, medir bolhas e só depois avaliar subdivisão interna. R0/R3/R6.
