# Zen 3 Optimization

O caminho CPU já detecta AVX2 quando aplicável e mantém fallback escalar. Não
foram aplicadas flags globais, afinidade, BIOS ou mudanças de sistema. PGO,
LTO e sharding de locks exigem baseline de gameplay e profiling autorizado;
permanecem candidatos não validados.
