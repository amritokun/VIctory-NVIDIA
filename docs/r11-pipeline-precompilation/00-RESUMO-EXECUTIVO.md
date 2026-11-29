# R11 — Resumo executivo

Auditoria estática de `878e464efe024f714734d017b711d86a4fa0a6aa` (Measure retained GPU pool blocks and probe private allocation sizes). O estudo usou código e fontes primárias públicas. A cobertura e os ganhos no equipamento do usuário ainda precisam de medição. Nenhuma execução, compilação, teste, alteração de flags ou operação sobre caches foi feita.

**O caminho para zero compilação em jogo já existe em boa parte.** O VIctory persiste DXIL, registra receitas de PSO, aquece em processos paralelos e carrega PSOs da biblioteca D3D12. Três coisas ainda podem falhar independentemente: encontrar o shader na variante exata, reconstruir a PSO com a mesma descrição efetiva e ter o objeto D3D12 pronto antes da primeira demanda. Uma marca do warm não comprova nenhuma das três para uma sessão futura.

O compromisso de 100% é viável para uma lista fechada de PSOs válidas, sob o mesmo perfil e com preparação concluída antes do consumo. Para um título inteiro seria necessário inventariar também os estados e variantes que o executável produz dinamicamente. O scanner atual não dá essa garantia.

**Primeira PR proposta:** instrumentar a rota de criação existente para medir trabalho duplicado, misses e espera no caminho crítico. A primeira intervenção funcional candidata para FPS real é reduzir compilação duplicada por chave exata, se a telemetria confirmar recorrência. Em estabilidade, a prioridade é confirmar presença de cada entrada na biblioteca antes de considerar o warm concluído.

| Documento | Conteúdo |
| --- | --- |
| [01](01-AUDITORIA-CACHES-ATUAIS.md) | Caminho do shader até o driver, warm e falhas |
| [02](02-PRECOMPILACAO-INTEGRAL.md) | Limites da descoberta e preparação |
| [03](03-REFERENCIAS-EXTERNAS.md) | Estratégias externas e relação com o HEAD |
| [04](04-INVALIDACAO-SELETIVA.md) | Dependências e política por camada |
| [05](05-ARQUITETURA-ALVO.md) | Preparação, prontidão e orçamento |
| [06](06-PREVISAO-DE-GANHOS.md) | Atribuição e protocolo de medição |
| [07](07-RANKING-DE-PRS.md) | Candidatas independentes e critérios de decisão |
| [Relatório final](RELATORIO-FINAL-R11.md) | Dez respostas para consolidação |
