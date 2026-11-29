# Roadmap do MVP

| Etapa | Escopo | Saída verificável |
|---|---|---|
| 0 · Inventário | Contar chamadas, objetos vivos, gerações de lista, touches de memória, usos de indirect e produtores por frame. Usar recorder host de forma independente para comparar resultado. | Lista de cobertura e primeiros pontos de exclusão de uma cena estática candidata. |
| 1 · Caminho vertical | Uma fila lógica, uma lista com draw, snapshot de buffers, textura suportada, descrição de descritor/PSO e shader sintético. Gravação por marcador e player independente. | Mesmo resultado em processo novo com a tradução e submissão observadas na build de replay. |
| 2 · Cena real | Tecla arma captura limitada entre Presents. Estado inicial com quiescência, listas prévias e deltas CPU entre submits. Reusar comandos thin e adicionar opcodes exigidos pela cena. Começar com uma cena estabilizada sem remaps, I/O consumidor, MSAA ou indirect com endereços opacos na janela. Múltiplas filas lógicas somente se exigidas pela cena e suportadas. | Primeiro frame real equivalente com o título fechado. Validar dois loops restaurados, incluindo recursos temporais da cena. |
| 3 · Benchmark | CLI de repetição e runner A/B externos ao título. JSON/CSV, visual e offscreen conforme suporte, comparabilidade antes de cronometrar. | A/A com dispersão registrada e A/B de uma alteração conhecida em etapa realmente percorrida. |
| 4 · Generalização | Múltiplos frames e filas, remaps e aliases dinâmicos, indirect complexo, replay temporal, scheduler I/O e captura circular. | Checkpoints encadeados, cobertura validada por cenário, status fiel em perda ou orçamento excedido. |

A prova sintética reduz o custo de depurar a infraestrutura antes de usar a cena real. A etapa 2 encerra o MVP funcional. A etapa 3 entrega o benchmark inicial. Subir escopo em ordem dos bloqueios observados e preservar a ferramenta host atual como referência. Escolher um subconjunto fiel da cena é preferível a aceitar um frame com operações descartadas invisivelmente.

O risco mais alto é o custo de restaurar o estado de entrada. Medir logo no primeiro corte real quanto tempo vai para dreno, leitura, descompressão, restauração, tradução e prontidão. Se o orçamento estourar, reduzir o conjunto de conteúdo inicial a partir de dependências verificadas, deduplicar blocos e carregar em ordem de uso antes de investir na captura circular.
