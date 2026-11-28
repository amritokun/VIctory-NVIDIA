# Engine Reconstruction

Branch: `experimental/engine-reconstruction`  
Base preservada: `b104c44`

## Estado

As fases H–J foram iniciadas com auditoria do tradutor, cache, pipeline,
ExecuteIndirect, descritores, memória, Streamline e apresentação. A única
alteração aprovada nesta etapa é a serialização por chave de conversões
concorrentes do cache, no commit `22f4546`.

Não foram alterados shaders do jogo, drivers, Windows, caches existentes,
arquivos do jogo, DRM ou saves. As fases I e J não foram declaradas concluídas;
dependem de profiling e, para gameplay, validação manual.

## Arquitetura observada

O caminho de shader é container console → tradução interna → DXIL → criação de
PSO. Shaders internos de clamps/workers usam D3DCompile `cs_5_1`; o tradutor
interno emite DXIL com configurações de wave detectadas pelo dispositivo. O
cache de tradução é content-addressed e versionado por fingerprint, settings e
host.

O caminho de comandos já contém ExecuteIndirect, command signatures, scratch,
clamps, batching, budgets e barreiras explícitas. Merge de indiretos é
condicional a kind, pipeline, bindings, epoch, buffer, stride, offset e
ausência de count buffer.

## Próximos bloqueios técnicos

- DXC oficial não está disponível no ambiente; não foi instalado.
- A captura antiga contém DXIL gravado e não mede alterações de shader novas.
- Não há profiling Nsight autorizado/disponível nesta sessão.
- Gameplay real exige validação manual e não foi declarado sem essa execução.
