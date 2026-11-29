# Atribuir tempo a mesh, espera e execução

O relatório associa ~19,8 ms a mesh e observa WFI alto nos passes caros, sem captura que isole as causas. Os principais shaders de mesh examinados historicamente usam ReadLaneFirst e não apresentam as trocas de LDS que explicam os casos caros de wave64 compute. Assumir esse padrão para a baseline nova exige retomar os contadores. DXIL longo mede representação. Timestamp ao redor do draw mede posição na fila e pode capturar backlog, barreiras e trabalho anterior. [Histórico, seções 5 e 12](../findings-rtx4070.md)

## Captura e diagnóstico

1. Repetir a mesma sequência em regime aquecido e medir frame apresentado, CPU prepare, execução por fila e emparelhamento de present. Registrar resolução, configurações, driver, clocks, temperatura, heap residente, PCIe e ordem das amostras. Separar primeiros frames e modos lentos. Publicar mediana, p95/p99, dispersão entre repetições e tamanho da amostra.
2. Anotar markers fora de loops quentes por produtor, patch de indireto, args/count, AS, MS, PS, clear, cópia, coerência, query, espera e present. Associar ID de submissão e alocação, sem guardar conteúdo do título no checkout. Capturar primeiro com baixa instrumentação e repetir com instrumentação para dimensionar o overhead.
3. No PIX GPU Capture, confrontar TOP→EOP e EOP anterior→EOP atual. O primeiro pode incluir contenção em paralelo; o segundo pode zerar um trabalho sobreposto. PIX Timing Capture ou Nsight GPU Trace em execução capturada serve para ver sobreposição real. Replay de timing PIX pode serializar filas.
4. No Nsight GPU Trace, alinhar WFI, mudanças de pipeline/subcanal, shader occupancy e atividade de motores. Usar shader profiler com amostragem quando suportado no hardware/driver. Amostras de stall são distribuições condicionadas ao estágio e janela. Comparar com warps elegíveis, ocupação, atividade de LSU/cache e tráfego local. Na Ada usar as capacidades realmente expostas e evitar depender de eventos detalhados de outras gerações.
5. Construir cadeia a partir de writers, readers, fences, mudança de layout, args/count e execução no mesmo engine. Medir a união temporal de intervalos das categorias. O maior efeito causal aparece quando a alteração encurta o trecho até o último consumidor e o frame.

| Sinal | Hipótese concorrente | Intervenção diagnóstica |
|---|---|---|
| WFI alto, SM ativo baixo, consumidor termina logo depois | Produtor, dreno, mudança de subcanal, GPU sem submissão | Reduzir custo de um produtor equivalente ou replay com inputs materializados. Ver deslocamento no consumidor e no fim de frame. |
| Warps ativas baixas e registradores elevados | Poucos grupos, LDS por grupo, limite de export ou registrador | Medir grupos, ocupação teórica e observada, reduzir vivos em variante equivalente. |
| Tráfego local e scoreboard | Spill ou array privado legítimo, latência de memory path | Relacionar a instruções/bytes locais quando ferramenta expõe e comparar redução causada por reescrita do temporário. |
| Scoreboard alto, muitas warps elegíveis insuficientes | Dependência de load, latência de ray query, sincronização | Observar cache, atomic e dependência de cadeia. Encaminhar uma leitura comprovada ou reduzir vida do estado de query. |
| Throughput alto de unidade específica | ALU especializada, export, raster ou largura de banda | Isolar lote representativo e variar volume sintético mantendo forma de workload. |
| Vários dispatches auxiliares antes de mesh | Adaptação de indireto/coerência ou producer legítimo | Agrupar auxiliares independentes ou dispensar patch por identidade de ABI. Preservar args e count byte a byte. |

Isolamento com snapshot de inputs ou retirada de produtor é controle diagnóstico em replay sintético, somente para atribuir causalidade. O A/B que comprova ganho roda grafo completo, mantendo recursos, contagens e efeitos. Ao testar ligação MS→PS, comparar primitivas/índices, exports, semânticas de cull/clip, profundidade e UAVs. Ao testar AS→MS, comparar dimensões e payload antes de olhar imagem. Priorizar shaders com atividade demonstrada, potencial de transformação concreta, presença no caminho crítico e efeito de frame acima da variabilidade.

[PIX GPU Timing](https://learn.microsoft.com/en-us/windows/pix/gpu-captures/collect-timing-data) · [Nsight GPU Trace](https://docs.nvidia.com/nsight-graphics/UserGuide/gpu-trace-overview.html) · [Nsight Shader Profiler](https://docs.nvidia.com/nsight-graphics/UserGuide/shader-profiler.html)
