# Ranking de PRs

Ordenação por capacidade de isolar valor e preservar correção, considerando a dependência principal e a força da rota já existente. Cada item pode ser abandonado individualmente.

| Ordem | PR pequena | Escopo e promoção | Reversão |
|---:|---|---|---|
| 1 | **Atribuir Fill residente** | Somente telemetria de stage 0/1 e oráculo existente, conforme [06](06-PRIMEIRO-ATAQUE.md). A primeira mudança funcional, se houver oportunidade, é preencher uma única classe de recusa com prova explícita. | Retirar instrumentação ou desligar via chave existente. |
| 2 | **Refresh nos gaps de pending** | Medir prova positiva sem alterar resultado, depois um gate de skip. A remoção de snapshots de ahead sem leitor pode ser commit separado, sem misturar os deltas. | Manter fallback anterior sob o gate e comparar faixas atualizadas. |
| 3 | **Threshold por densidade em sends** | Uma classe de backing/staging e um ponto de seleção de copy/scatter. Medir bytes e custo exclusivo sob streaming. | Toggle por classe, mesma vida útil e caminho de alocação. |
| 4 | **Indireto homogêneo** | Um tipo, sequência contígua, prova de produtor e assinatura. Primeiro contar, depois reduzir chamadas/patch sem mudar contagem ou clamps. | Drenar antes de mudança de rota e restaurar emissão por chamada. |
| 5 | **Fetch compacto** | Decisão GPU para uma classe com baseline residente, limite de scratch e recuperação no overflow. Promover só com bytes físicos e espera reduzidos. | Desligar, drenar resultados e voltar a flags + fetch. |

Investigar tabela de VA/descritores posteriormente, quando houver argumentos produzidos na GPU com lookup CPU realmente removível. Fila COMPUTE é variante de escalonamento de um helper já medido. A comparação com a DIRECT deve manter o mesmo trabalho. Adiar generalização de autoridade por intervalo até validar o caso privado e provar a primeira observação CPU. [Arquitetura](03-ARQUITETURA-GPU-DRIVEN.md) · [Estimativas e testes](04-PREVISAO-DE-GANHOS.md)
