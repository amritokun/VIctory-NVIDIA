# Previsão condicional para a cena de 75 ms

O dado suficiente para números observados é a baseline de 74,8–77,3 ms informada pelo usuário. Ela corresponde aproximadamente a 13 FPS. A auditoria estática não identifica o orçamento removível de cada PR nem a exposição no caminho crítico. O planejamento admite manter ~75 ms mesmo com economia interna. Use os cenários abaixo como funções de medições futuras.

Defina C e G como comprimentos das cadeias concorrentes dominantes de CPU e GPU, E como a cauda exclusiva, em uma aproximação local `75 = E + max(C,G)`. Use uma trilha de dependências para verificar essa aproximação. Uma intervenção que altera a ordem dos envios precisa de reconstrução da cadeia. Para pacote k, cₖ e gₖ são reduções internas **incrementais líquidas acumuladas**, medidas sobre a mesma baseline, descontando todo trabalho compartilhado e custos novos. A redução real modelada é `Xₖ = max(C,G) − max(C−cₖ,G−gₖ)`. FPS = `1000/(75−Xₖ)`.

| Após | Pessimista | Provável condicionado ao A/B | Otimista condicionado à exposição |
|---|---|---|---|
| P01 | CPU 0 ou custo líquido, GPU 0, FPS ~13 ou menor; rejeitar regressão | CPU c₁ > 0 se lock/cópia medíveis, GPU 0, redução entre 0 e c₁ limitada à folga até G | CPU c₁ até custo documentado do snapshot, GPU 0, X₁ = c₁ se a cadeia CPU toda encurtar e seguir dominante |
| Três (P01–P03) | CPU 0 se ASK_FIRST/join escassos, GPU 0, ~13 FPS | CPU c₃ do pacote pareado, GPU 0, X₃ limitado por G e pacing | X₃ = c₃ se o pacote tira scans do caminho crítico sem deslocar custo a gravação/espera |
| Cinco (P01–P05) | CPU 0 se provas/fallback e novos sorts custam a economia, GPU 0, ~13 FPS | CPU c₅ medido com gaps elegíveis e união mais barata, GPU 0, X₅ pela mesma regra | X₅ = c₅ se CPU continuar dominante e nenhuma dependência reabrir |
| Conjunto recomendado (P01–P12 que passarem os gates) | CPU/GPU 0 após descartar PRs sem benefício, ~13 FPS | CPU cₙ e GPU gₙ medidos em pacote, gₙ requer cobertura de helper ou outra redução GPU demonstrada, Xₙ pelo máximo das cadeias | Ambas caem e Xₙ segue a cadeia remanescente. Medir também shipping CPU→GPU e cauda E antes de extrapolar |

Para leitura quantitativa da função, 1/3/5/10/12 ms efetivos removidos de 75 ms dão 13,51/13,89/14,29/15,38/15,87 FPS. São pontos de sensibilidade, sem atribuição aos pacotes. Se uma captura independente mostrar cadeia GPU de 63 ms e cauda zero, qualquer conjunto CPU-only tem teto de ~15,87 FPS; 63 ms do overlay sozinho não satisfaz essa hipótese. Para 20/25/30 FPS o pacote precisaria retirar respectivamente 25/35/41,67 ms do próprio frame. O R10 não identifica economia comprovada perto desses valores. Ganhos de V1 e correções de shader ficam fora da tabela para evitar dupla contagem e mudanças na carga comparada.

## Protocolo para fechar as estimativas

| Captura do usuário | Dados mínimos para decidir |
|---|---|
| Baseline release, cena estática e roteiro com streaming | ID do binário, perfil, frame único, qualidade, cap, RT, link PCIe sob carga, BAR, VRAM por classe e pressão. Registrar previamente a duração e excluir warm-up pelos mesmos critérios |
| Log de preparação e card clock | `submit_split_line` fornece write-watch e parcela de descoberta, steps/flushes, snapshots, sends e waits; `card_clock_line` separa fila vazia, CPU trabalhando durante gap e CPU esperando GPU. Ler em janelas sincronizadas |
| Build de diagnóstico pareado | Atribuir perda por tipo de comando, dedup e PSO, medir colunas de CPU por worker e wall time final. Contar por lista e geração. Distinguir máximo de EI de contagem consumida e comandos auxiliares de título |
| Trilha CPU/GPU e VidMM | Identificar por fila cada handoff atrasado, o produtor da fence, cópias, execução, WFI, tráfego PCIe e mudanças de residência. Separar estado normal e lento |
| A/B cumulativo | Comparar k com k−1 na mesma cena e também pacote completo com baseline. Somar apenas deltas sequenciais cuja composição foi validada; recalcular exposição crítica após cada mudança |

[Modelo por carga](06-ESCALABILIDADE-CPU.md) · [Critérios de A/B](09-RANKING-DE-PRS.md)
