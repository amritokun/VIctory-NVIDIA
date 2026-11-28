# Shader Cache

## Alteração validada

`victory-pipeline::Cache` agora mantém uma trava por `CacheKey` compartilhada
entre clones do mesmo cache. Depois de esperar, cada worker revalida o arquivo
publicado antes de converter. Chaves distintas continuam podendo converter em
paralelo.

Isso evita traduções duplicadas e disputas de publicação quando vários workers
pedem o mesmo shader simultaneamente. A escrita continua temporária e atômica.

## Testes

`cargo test -p victory-pipeline cache::tests` passou com 8 testes, incluindo
8 threads concorrentes e exatamente uma conversão.

O comportamento de cache danificado, falha de publicação, versionamento e
cache fora do repositório continua coberto pelos testes existentes.
