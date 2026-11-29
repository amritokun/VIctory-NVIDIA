# Benchmark automatizado

## Modos e relógios

| Modo | Comportamento |
|---|---|
| Acelerado | Admitir entrada pronta assim que seus predecessores permitirem. Preservar waits necessários e backpressure do runtime. Sem sleeps por submit, VSync obrigatório ou pacing herdado. |
| Temporal | Liberar eventos de produtores externos pelo relógio monotônico relativo à captura e pelas dependências. Se a build atrasar, registrar atraso por evento sem deslocar as próximas chegadas arbitrariamente. Medir separado o tempo programado de pacing, trabalho e espera causal. |
| Visual | Apresentação pelo caminho normal, com resolução, FG e modo de janela documentados. |
| Headless | Completions e limites de frame offscreen para a parte compatível. Identificar quais operações de present ficaram fora e comparar apenas configurações equivalentes. |

A janela de medição começa com o primeiro evento medido e termina na conclusão da GPU do último frame, sem drenar a GPU após cada frame. Cronometrar processo até ready, leitura, restore, warmup, tradução fria e janela separadamente. Uma variante fria usa cache isolado por build com entradas regeneradas. A quente usa warmup equivalente e restaura estado gráfico inicial sem apagar o cache aquecido.

## Comparação A/B

Receber dois executáveis e a mesma captura. Verificar versão, digest, cobertura e configuração antes das medições. Rodar um por vez, alternar pares AB/BA e registrar build, perfil, adaptador, driver, OS, resolução, flags efetivas, modo, cache, orçamento e ordem. Mesma máquina, presets, política de relógios/energia e modo FG. Registrar eventos de throttling e erros. Usar processo novo como referência de restore. Loops residentes podem reduzir custo se passarem a validação. Definir pareamento, warmup, limite de tempo e margem de equivalência antes de medir.

Usar a meta de 10–30 s quando houver amostra suficiente, sem descartar caudas para caber no tempo. Exportar amostras e tamanho efetivo. P50/P95/P99 usam método explícito e repetível, por exemplo nearest-rank, com P99 marcado exploratório quando a amostra for pequena. Reportar variação entre loops, delta percentual pareado e intervalo por reamostragem de pares/loops se houver repetições suficientes. Repetir um frame dá dispersão daquela carga e não representa a distribuição de gameplay.

## Métricas e exportação

| Métrica | Fonte e interpretação |
|---|---|
| FPS e frame time | Frames base completados / duração da janela e intervalos de conclusão. Reportar FPS efetivamente exibido, base e gerado, apenas no modo visual quando observável, junto do tempo entre presents. |
| CPU | Timers em tradução, gravação thin/host, preparo de submit e chamada ao driver. Separar tempo de CPU agregado e wall time nas etapas com workers. |
| Refreshes e descritores | Contagem tentada, materializada, descartada, hits/misses, bytes por direção, batching e cópias. Distinguir restore, trabalho de frame e diagnóstico. |
| GPU | Queries por fila/categoria para draw, compute, cópia, detile/refresh, composição. Calibrar timestamps com CPU quando correlacionar filas. Durações sobrepostas não são aditivas. |
| Gaps e fences | Intervalos ociosos observados por fila, waits CPU/GPU, latência entre submit e início e entre sinal e liberação, pacing separado. |
| Memória e PCIe | Working set/commit do processo, uso e budget local/não local DXGI, contadores de upload/readback estimados. Tráfego físico só quando telemetria disponível, com fonte e unidade. |
| Equivalência | Contagem por opcode e fila, descartes por razão, hashes de checkpoints selecionados e métricas de diferença gráfica em execução de validação. |

JSON versionado com manifesto da medição, cobertura, status, amostras e agregados. CSV por frame, loop e resumo com chaves de par A/B, build, modo, unidades nos nomes e valores indisponíveis vazios. Usar `null` e motivo no JSON para métricas indisponíveis. Exportar ambos fora da árvore. Executar readbacks de equivalência e instrumentação detalhada em passada separada quando interferirem no timing. Falha de cobertura ou equivalência invalida comparação de throughput.
