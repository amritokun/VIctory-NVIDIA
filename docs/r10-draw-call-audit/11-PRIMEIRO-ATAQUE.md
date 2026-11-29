# Primeiro ataque

**P01 — remover os snapshots descartados de intervalos do write watch.** Em duas rotas do Batch, `ahead_snapshot_into` toma o journal e copia `ahead` para um vetor reaproveitado. A rota front apenas cria uma referência sem uso; a rota flush segue para `nothing_new` ou `nothing_new_all`, que consultam suas fontes próprias. Não há uso da cópia na decisão. A economia estrutural é certa quando essas chamadas são alcançadas. Ganho provável em ms e FPS é indeterminado, com zero observável plausível. É a intervenção com melhor prova estática, esforço baixo e menor superfície de dependências. O primeiro walk de steps a remover segue em P02/P03, conforme cobertura.

| Comparação | Decisão |
|---|---|
| V1 política de VRAM | E1/E2 já estão no HEAD; medir ativação, residência, pressão, link e passagem pela política antes de escolher E3. V1 pode ter alavanca maior que P01 quando o barramento for dominante |
| C0 LTO | Manter como A/B independente. Escopo de edição pequeno e superfície de execução grande, ganho desconhecido |
| C1 resumo por lista | Dividir em P02/P03/P05/P06; priorizar uma eliminação por vez, sem plano monolítico |
| C2 refresh por evento | Primeiro medir fallback por gap e volume de proofs; avançar quando cobertura/custo e invariantes forem demonstrados |
| C3 segundo estágio de submissão | Postergar até trilha mostrar trabalho suficiente que possa sair da serialização com invariantes de fence preservados |
| U1 upload | Preservar enquanto candidato para PCIe medido; separar bytes, CPU de staging, throughput e risco de WC regressivo |
| H1 helpers GPU | Medir GPU exclusiva e cobertura de patch equivalente. Começar pela classe P12 se a prova e frequência sustentarem |

A mudança de prioridade sobre Opus é local: P01 pode seguir como primeira intervenção de CPU de baixo custo, em paralelo ao diagnóstico M0-R feito pelo usuário. E1/E2 tornam o próximo teste de V1 mais específico. A mensagem CPU e a contagem maior não rebaixam a investigação de residência e não justificam C2/C3 antecipados.

[Prompt](12-PROMPT-PRIMEIRA-PR.md) · [Primeiro ataque do R9](../r9-opus/08-PRIMEIRO-ATAQUE.md)
