# Arquitetura de captura e replay

## Fronteira de entrada

Capturar nos objetos do runtime D3D12.X, antes de baixar chamadas para D3D12 host. Registrar criação, mutação e destruição dos objetos, dados copiados na própria chamada e referências aos dados consultados depois. Compartilhar o despacho de operações pelo thin e pelas entradas atuais. Cada build usa seus próprios workers, cache de shaders, planejamento de coerência, materialização de descritores, cópias e submissão. Trabalho auxiliar da build, como relay e detile, é consequência desse fluxo.

Usar um censo leve desde a criação do device, inclusive das gerações de listas fechadas ainda submissíveis. O gatilho arma um corte na fronteira entre frames. Uma tecla livre, escolhida após verificar atalhos existentes, envia a mesma requisição de um marcador local. A captura inicial é manual e com duração limitada.

## Corte consistente

1. Bloquear a admissão de novas operações durante o corte controlado e fechar o epoch dos produtores de memória. Assentar listas thin e filas já admitidas, fences e landings que pertencem ao prefixo. Present sozinho não constitui uma barreira global. Se produtores não puderem ser contidos, invalidar o corte ou usar um epoch posterior com confirmação.
2. Congelar receitas dos objetos vivos, listas reusáveis, fences concluídas, mapeamentos e heap slots com seus históricos de geração. Começar o MVP num ponto sem submissão, remap nem I/O em voo. A quiescência é custo de captura, fora da medição.
3. Determinar conteúdo lido antes de ser escrito e conteúdo que permanece vivo por alias/sub-recurso. Inicialmente aceitar superset limitado de buffers, texturas e páginas guest dos heaps usados. Bindless exige cobertura conservadora dos slots acessíveis. Omissão só com prova de sobrescrita integral e sem leituras anteriores.
4. Guardar bytes da autoridade no corte. Páginas guest precisam de layout original. Histórico produzido pela GPU pode exigir readback lógico por sub-recurso e inicialização explícita de estado no replay. Se não houver representação fiel, rejeitar a cena. A restauração pode inicializar estado herdado, mas trabalho da janela deve voltar a acontecer na build candidata.
5. Gravar eventos até o último Present inclusive, com ordem por produtor, edges de dependência e deltas de memória na fronteira de consumo. Snapshot e deltas são publicados como uma unidade validada.

## Escritas e remapeamentos

Write watch identifica candidatos, incluindo fallback de comparação para regiões sem cobertura. Um delta contém os bytes CPU efetivamente publicados antes da próxima leitura, com identidade do backing e versão. Excluir bytes de writes originados na GPU ou explicitamente modelá-los como resultado de trabalho anterior, em vez de reaplicar páginas mistas de outra execução. Se os produtores escrevem a mesma página e não há rastreio preciso, admitir apenas regiões exclusivas ou invalidar. Usar epoch compartilhado ou congelar produtores no snapshot para evitar reset do write watch apagando uma escrita concorrente. Não consumir o cursor que o runtime usa para suas próprias decisões. No replay, aplicar os deltas pelas alocações e superfícies guest, usando as notificações de CPU/remap esperadas pelo runtime.

Separar faixa virtual, backing físico e objeto de recurso. Duas faixas podem mapear o mesmo backing. Registrar transações atômicas de remap, offsets, direitos, geração e os pontos em que o mapeamento fica visível. Identificar reuse de slot, memória ou endereço por nova geração. A build recalcula invalidações e materializações. Indirect, descriptors inlined e estruturas em buffers que contêm endereços exigem relocação tipada, inclusive resultados gerados pela GPU. Cobertura desconhecida impede replay válido.

## Submissão, I/O e Present

Capturar a geração das listas em cada submit, ordem por fila, queue wait e signal, signal CPU, observações de fence usadas para liberar produtores e fronteiras de frame. Conservar a dependência causal de qualquer ação do título que altere a entrada gráfica. Esperas CPU sem consumidor gráfico ficam fora da sequência. Nunca sincronizar todas as filas a cada submit durante a medição. Present registra planos e metadados, e o replay visual usa o caminho de apresentação atual. Headless usa destino offscreen quando isso preserva a carga comum, com escopo explícito para quaisquer diferenças.

Para streaming, registrar request lógica, identidade e faixa da fonte, prioridade, batch, compressão, destino por páginas e geração, status e dependência entre publicação e consumo. Um modo para a carga gráfica pode injetar bytes no ponto de visibilidade com contabilidade própria. Medir I/O ou decode exige fonte comprimida/original local e execução pelo scheduler real. A ordem causal vale nos dois modos.

## Janela circular e restauração

Evoluir para checkpoints periódicos ancorados num log com segmentos por frame, dedup por bloco e retenção por orçamento de bytes. Para salvar os últimos N frames, fixar o checkpoint anterior ou igual ao primeiro frame solicitado e conservar todo o prefixo necessário, incluindo blobs e gerações referidos. Rodar o prefixo fora da janela medida. Expulsar checkpoint e segmentos dependentes como unidade. Em overflow ou perda de um produtor, invalidar o intervalo até o próximo corte consistente e reportar a janela realmente disponível. Readbacks assíncronos e cópias por faixa só entram depois de demonstrar equivalência com a captura de corte controlado.

No replay, criar um runtime sem loader e reconstituir receitas, memória, listas anteriores, valores de fences e estados. Esperar conclusão do loop anterior e restaurar o estado na ordem de dependência. Usar processo novo como referência para isolamento dos singletons e dos caches. Reuso em processo depende de equivalência contra essa referência.
