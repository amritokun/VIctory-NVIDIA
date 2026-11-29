# R16 · Resumo executivo

O VIctory já reproduz localmente trabalho D3D12 **do host** sem executar o título. O R16 propõe replay das **entradas de D3D12.X**, incluindo estado de memória no corte, para que cada executável candidato volte a traduzir shaders e comandos, resolver descritores, preparar a coerência e submeter a carga. O replay atual continua útil como referência de diagnóstico. [Auditoria](01-INFRAESTRUTURA-EXISTENTE.md)

O menor caminho para chegar a uma cena estática é capturar um frame entre dois Presents de uma cena estabilizada, com uma fila lógica de trabalho e um checkpoint explícito. Reutilizar os construtores e o despacho do thin, a infraestrutura de readback quando representar o estado de entrada, e o caminho de submissão do runtime. Primeiro provar o trajeto com uma carga sintética, depois selecionar a primeira cena real cuja cobertura seja completa. Cena estática pode ter históricos, culling e listas reutilizadas. A seleção depende da auditoria do frame, não da câmera parada. [MVP](07-ROADMAP-MVP.md)

| Decisão | Consequência |
|---|---|
| Capturar receitas e bytes de entrada | Mudanças na nova build aparecem nas etapas medidas |
| Restaurar um corte antes de cada repetição | Históricos, fences e recursos escritos começam no mesmo estado |
| Validar cobertura e resultado antes de calcular ganho | Uma execução incompleta não vira benchmark |
| Priorizar capacidade acelerada no MVP | Sequenciamento temporal e streaming entram depois |

Até 10 s de inicialização e 10–30 s por benchmark com amostra suficiente são metas a verificar localmente. Leitura, restauração, tradução fria e janela medida terão tempos próprios. O R16 precede o roadmap de FPS e estabilidade, pois reduz o custo de validar ambos. Esta entrega é uma investigação estática sobre o checkout em `2277b7ad`, sem dados ou medições do título. Capturas, imagens e resultados locais ficam fora do repositório. [Política](../asset-policy.md)
