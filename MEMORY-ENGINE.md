# Memory Engine

`memory`, `shadow`, `copystat`, `residency`, `pool` e descritores foram
auditados. O código preserva fences, estados, write-watch, residência e
recursos em uso. Sharding de locks, eviction agressivo e compressão não foram
implementados sem uma medição específica e prova de ordenação.

O benchmark de overhead de passes mostrou mediana de 23,9 us no modo anterior
e 5,2 us com helpers aquecidos; isso é resultado sintético, não FPS do jogo.
