# Shader Cache

## Alteração validada

`victory-pipeline::Cache` agora mantém uma trava por `CacheKey` compartilhada
entre clones do mesmo cache. Depois de esperar, cada worker revalida o arquivo
publicado antes de converter. Chaves distintas continuam podendo converter em
paralelo.

Isso evita traduções duplicadas e disputas de publicação quando vários workers
pedem o mesmo shader simultaneamente. A escrita continua temporária e atômica.

## Testes

The coordination registry now uses `Weak<Mutex<()>>` and prunes dead entries
after it grows beyond 64 keys. This prevents one lock from being retained for
every shader requested during a long session.

After this change, `cargo test -p victory-pipeline cache::tests` passed 9 tests,
including 66 distinct keys without unbounded lock retention.

O benchmark sintético executado diretamente no binário de testes, com oito
threads e 64 solicitações por cenário, mediu 13,7377 ms para a chave igual
(1 conversão) e 100,5836 ms para chaves distintas (64 conversões). O primeiro
resultado confirma a deduplicação; o segundo confirma que chaves diferentes
não ficam serializadas por uma trava global. Não é uma medição de FPS do jogo.

`cargo test -p victory-pipeline cache::tests` passou com 8 testes, incluindo
8 threads concorrentes e exatamente uma conversão.

O comportamento de cache danificado, falha de publicação, versionamento e
cache fora do repositório continua coberto pelos testes existentes.
