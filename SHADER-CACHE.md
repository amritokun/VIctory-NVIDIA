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

`cargo test -p victory-pipeline cache::tests` passou com 8 testes, incluindo
8 threads concorrentes e exatamente uma conversão.

O comportamento de cache danificado, falha de publicação, versionamento e
cache fora do repositório continua coberto pelos testes existentes.
