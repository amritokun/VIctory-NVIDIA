# R11 — Arquitetura-alvo

Preservar o fluxo existente e tornar verificável a sua prontidão.

```mermaid
flowchart LR
    F[Arquivos locais] --> L1[L1 DXIL e metadados]
    T[Criações interceptadas] --> L2[L2 Receitas e demanda por fase]
    L2 --> P[Preparação no perfil da sessão]
    L1 --> P
    P --> L3[L3 Biblioteca D3D12 validada]
    L3 --> A[Objetos prontos para a próxima fase]
    A --> D[Draw e dispatch completos]
```

1. **Preparar fora da sessão.** Usar o scanner e o warm existentes. Alimentar a lista por fase com receitas do book. Deduplicar trabalho por chave exata, aproveitar L1 e criar somente entradas L3 ausentes e suportadas. Validar Store/Serialize e, no processo seguinte, validar a entrada com Load sem cair em Create durante a verificação. Uma marca é evidência da geração em que foi confirmada e pode ser revista por compactação/rejeição.
2. **Completar o conjunto iminente em loading.** Reutilizar `make::prefetch` e adoção de Pending. Priorizar primeiro uso e custo histórico, distinguindo loads de builds. Um gate futuro registra quantas chaves faltam e garante prontidão antes de liberar a fase quando há sinal confiável do título. A garantia exige que a fase de preparação termine antes do draw e que o dispositivo, configuração e orçamento sejam compatíveis. Em loading, o trade-off é o tempo de espera visível. Sem fronteira confiável (por exemplo, mundo contínuo), medir readiness e usar janela de previsão em vez de afirmar garantia.
3. **Limitar residência.** Biblioteca em disco guarda o universo conhecido. Pré-materializar o conjunto quente da próxima fase, manter índice leve das entradas frias e reaproveitar referências dos wrappers enquanto necessárias. Expulsar referências próprias por orçamento só quando não houver dependência de objetos vivos ou listas em voo. LRU é uma política possível para referências reaproveitáveis, subordinada a prazo e segurança das fences. Páginas mapeadas, buffers temporários de Serialize, objetos e alocações privadas do driver são grandezas distintas. Medir commit/working set, bytes de arquivo e orçamentos WDDM em segmentos local e não local.
4. **Tratar o inesperado.** Um miss inédito durante a fase quebra a garantia daquela sessão. Preparar em ponto seguro, ou aguardar a PSO correta no caminho de demanda e registrar o incidente. Erro permanente permanece erro de compatibilidade. Incluir essas chaves na cobertura bruta. Caminhos que pulam ou trocam shaders por variantes incompletas não contam como sucesso.

Critério por fase e perfil fixo, usando conjuntos de chaves deduplicadas e contadores por evento. Reportar separadamente `L1 hits / lookups`, `L3 Loads aceitos / lookups D3D12` e `primeiras demandas já prontas / primeiras demandas`. Um Pending reaproveitado pode evitar lookup. Medir também invocações de tradutor, chamadas Create, espera causal por pipeline, recusas e comandos omitidos. Para o conjunto conhecido e válido, o alvo é prontidão de 100%, zero traduções ou Create em gameplay e zero espera de compilação. Contar separadamente chaves incompatíveis, não capturadas e não preparadas; divulgar cobertura bruta sobre todas as demandas do trajeto. Um hit de disco ainda pode bloquear em Load, portanto a aceitação inclui a primeira demanda encontrar o objeto pronto.

[Prefetch e adoção](../../crates/victory-gpu/src/pipeline/make.rs#L766) · [Persistência L3](../../crates/victory-gpu/src/pipeline/library.rs#L1041) · [Retenção e compactação](../../crates/victory-gpu/src/pipeline/library.rs#L1153)
