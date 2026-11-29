# Amplificação de trabalho na CPU

Uma mesma faixa pode ser nomeada por vários bindings. A gravação faz lookup e tenta dedup; a submissão agrega cobertura por shadow para o watch, pode examinar a faixa para conflitos, elabora a sequência de refreshes e consome os steps na ordem. Dentro de um flush a prova de limpeza pode consultar cobertura do journal e stamps por página. Um resultado inconclusivo volta pelo fallback, que visita `pending`, consulta writes e compara bytes. Assim um mesmo endereço pode ser processado em várias camadas mesmo quando a GPU recebe os mesmos bytes. O código comprova os pontos de repetição; multiplicadores por frame precisam de census.

| Trabalho | Unidade de reuso defensável | Limite |
|---|---|---|
| Metadados de shader/PSO, mapa de parâmetros e máscara IA | Por PSO | Dados efetivos de tabela/constantes permanecem por estado |
| Imutáveis do stream e presença de Copy/Run | Por geração de gravação da lista | Flush de indiretos e publicação do último chunk precisam preceder consumo |
| Cobertura de refreshes para watch | Por lista e união por submissão | Listas sintéticas e split/join mudam conjunto; cobertura ampla não é plano de uploads |
| Alias/VA | Por identidade e geração de mapeamento | Remap, identidade Arc, overlap e visibilidade de bytes são dimensões distintas |
| Provas de limpeza | Por intervalo, shadow e estado publicado numa fase | Eventos CPU, writeback e writes GPU podem invalidar entre fases; fallback continua obrigatório |
| Snapshots de writeback | Por versão, faixa e momento do produtor | Um snapshot antes de outro produtor pode ser obrigatório |
| Métricas e scratch | Por flush/submissão e thread | Agregar contadores reduz atomics; preservar reset da janela, reentrância e isolamento entre workers |
| Apresentação | Por frame | O host precisa respeitar a cronologia de publishes e efeitos travados por fence |

`Batch::add` já usa lookup por shadow e cobertura de `ahead`. `run_deferred` invalida caches em `title_written` e chama `flush_one` em GpuWrite. O padrão retém dedup local, mas perde oportunidades entre flushes. Há custo fixo de acordar workers e esperar join: `flush_all` usa corte de 256 para sift e pelo menos quatro para wide update, com grão 8 na prova em massa e grão 1 em outro ramo. Cobertura, p95 e tempo de pool devem orientar qualquer ajuste.

A contenção potencial se concentra no lock de submissão, journal, `Deferred`, mapa de memória/descriptor e coordenação de worker. Um lock por lista pode ser praticamente incontestado e ainda custar. Espera medida discrimina esse caso do lock global. O maior bloco redundante historicamente observado é provar limpeza em grande volume. A maior redundância inequívoca e isolada encontrada está nos snapshots sem consumidor.

[Batch](../../crates/victory-gpu/src/host.rs#L12353) · [Watch](../../crates/victory-gpu/src/watch.rs#L1242) · [Pool](../../crates/victory-gpu/src/shadow.rs#L2682)
