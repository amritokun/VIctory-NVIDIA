# 08 — Previsão de desempenho

## 1. Bases e premissas (explícitas)

| Cena do roadmap | Base usada | Frame | Partes conhecidas | Confiabilidade |
|---|---|---|---|---|
| **Parado** (cena de referência, sem streaming relevante) | B0 histórica | 55 ms (18 fps) | C ≈ 45, G ≈ 48, bolha 5–7 | Commit desconhecido; provavelmente anterior ao `GPU_RO_SKIP` |
| **Andando** | B0 + streaming leve | 55–60 ms (17–18) | Sem medição separada | **Premissa:** +0–5 ms sobre parado |
| **Dirigindo** | B0-D histórica | 90–125 ms (8–11) | Slow mode: todo passe 1,7–2× | Presença no HEAD não confirmada |
| **Cena pesada** | B1 (R10) | 75 ms (13,3) | DIRECT ociosa ~12 ms; "busy" ≤ 63 ms (inclui esperas); 8.263 operações | Perfil e commit não registrados |

**Observação que dá coerência às duas bases:** B1 tem 1,38× as operações de B0. G escala para 48 × 1,38 ≈ 66 (o medido em B1 é ≤ 63) e C para 45 × 1,38 ≈ 62 (o medido em B1 é ~75). As duas bases são compatíveis com **"B1 é uma cena mais pesada em que a CPU ficou crítica"**. Não é prova: o G0 confirma ou desmonta.

**Modelo:** `frame = max(C − ΔC, G − ΔG) + B`. Para B0 uso o B heurístico do R9 (6 / 4 / 2,5 ms com folga < 3 / 3–8 / > 8 ms). Para B1, onde a CPU é crítica, uso `frame ≈ max(C − ΔC, G − ΔG + 3)`. Ganhos de intervenções sobrepostas entram com desconto (A05 dentro de A06; A14 com A02).

**Hipóteses de G em B1** (o replay do G0 fixa o valor): pessimista G = 63, intermediária G = 55, otimista G = 45.

## 2. Economia acumulada que entra nos cenários

| Horizonte | Cenário | ΔC em B1 (ms) | ΔC em B0 (escala 0,6) | ΔG (ms) | Slow mode |
|---|---|---|---|---|---|
| **H1** (PR-01 a PR-05) | Pessimista | −3 (A07 2, A05 1) | −2 | 0 | Persiste |
| | Intermediário | −8 (A04 3, A05 2, A07 3) | −5 | 0 | Eliminado por A01 ou A02 |
| | Otimista | −14 (A04 6, A05 3, A07 5) | −8 | −1 | Eliminado |
| **H2** (roadmap completo) | Pessimista | −5 | −3 | −1 (A16 consome parte) | Reduzido 30% |
| | Intermediário | −16 (+A06 6 líquido, +A15 2) | −10 | −5 (A12 1,5, A13 1,5, A14 1,5, A16 +0,5) | Eliminado |
| | Otimista | −28 | −17 | −12 (A12 3, A13 3, A14 5, A17 1,5, A16 +0,5) | Eliminado |

## 3. Cenários

### H1: depois das cinco primeiras PRs

| Cena | Pessimista | Intermediário | Otimista |
|---|---|---|---|
| Parado (B0) | C 43 / G 48 → **52 ms, 19 fps** | C 40 / G 48 → **52 ms, 19 fps** | C 37 / G 47 → **49,5 ms, 20 fps** |
| Andando | 54–57 ms, 18 fps | 52–55 ms, 18–19 fps | 50–52 ms, 19–20 fps |
| Dirigindo | **90–125 ms, 8–11 fps** (slow mode persiste) | ~60 ms, **16–17 fps** (a pé + ~8 ms de streaming) | ~55 ms, **18 fps** |
| Cena pesada (B1) | C 72 / G 63 → **72 ms, 13,9 fps** | C 67 / G 55 → **67 ms, 14,9 fps** | C 61 / G 45 → **61 ms, 16,4 fps** |

### H2: roadmap completo

| Cena | Pessimista | Intermediário | Otimista |
|---|---|---|---|
| Parado (B0) | C 42 / G 47 → **51 ms, 19,6 fps** | C 35 / G 43 → **47 ms, 21 fps** | C 28 / G 36 → **40 ms, 25 fps** |
| Andando | 53–56 ms, 18–19 fps | 47–50 ms, 20–21 fps | 40–43 ms, 23–25 fps |
| Dirigindo | ~75 ms se o slow mode cair 30%, **13 fps** (ou 8–11 se nada mudar) | ~55 ms, **18 fps** | ~45 ms, **22 fps** |
| Cena pesada (B1) | C 70 / G 62 → **70 ms, 14,3 fps** | C 59 / G 50 → **59 ms, 17 fps** | C 47 / G 33 → **47 ms, 21 fps** |

**Leitura:**
- **Parado e andando (B0) são limitados pela GPU.** As cinco primeiras PRs, quase todas de CPU, movem pouco ali (~+1 fps). O que move B0 são as PRs de GPU (A12–A14) e o tamanho do G do título.
- **A cena pesada (B1) é limitada pela CPU.** Ali as PRs de CPU valem frame até G − ΔG + 3 passar a limitar.
- **Dirigir é o lugar do maior ganho das primeiras PRs:** acabar com o slow mode vale mais que todo o resto do H1 somado.

### Frame time, 1% e 0,1% lows

Não existe medição de lows no HEAD. A linha abaixo dá **metas condicionais** e o mecanismo que as decide, não previsões:

| Métrica | Base histórica | Meta H1 (intermediário) | Meta H2 (intermediário) | O que decide |
|---|---|---|---|---|
| 1% low a pé | P95/P99 com picos de 120–190 ms (≈ 5–8 fps) | ≥ 13 fps (≤ 75 ms) | ≥ 16 fps (≤ 62 ms) | Picos de memória/streaming (A02), PSO (A08) |
| 0,1% low a pé | Não medida | ≥ 8 fps (≤ 125 ms) | ≥ 10 fps | PSO na primeira demanda (A08), I/O |
| 1% low dirigindo | ≈ 6–8 fps (slow mode + picos) | ≥ 10 fps | ≥ 13 fps | Slow mode (A01/A02), PSO, lock de texturas |
| Estabilidade em streaming | O regime alterna normal ↔ lento | Nenhuma virada de regime; ≤ 1 frame > 100 ms/min | Nenhum frame > 2× a mediana em 95% dos minutos | A01/A02, A08, A09 |

## 4. O que seria necessário para 15, 20, 25 e 30 fps reais

| Meta | Frame | Parado / andando (B0) | Dirigindo | Cena pesada (B1) | Sustentação |
|---|---|---|---|---|---|
| **15 fps** | 66,7 ms | Já atingido | Acabar com o slow mode (A01 ou A02) | −8,3 ms na cadeia CPU (A04 + A05 + A07 no intermediário) com G_B1 ≤ 63 | **Sustentada** nos três, condicionada ao G0 confirmar B1 CPU-crítico e a causa do slow mode |
| **20 fps** | 50 ms | −5 ms, com a GPU limitando: ΔG ≥ 2–3 (A12/A13/A14) + ΔC ≥ 8 para encolher a bolha | Slow mode eliminado **e** B0 ≈ 42 ms | −25 ms nas duas cadeias: C ≤ 47 (A06 otimista + A15) **e** G_B1 ≤ 44 | **Sustentada a pé** (H2 intermediário: 21 fps). Dirigindo: **depende de descobertas** (só no otimista). Cena pesada: **depende do replay** mostrar G_B1 ≤ 45 |
| **25 fps** | 40 ms | C ≤ 37 **e** G ≤ 35 (ΔG −13): os tetos de A12–A14 no otimista | Não sustentada | Não sustentada | **Depende de descobertas**: tetos do replay (`--buffers vram`, `--skip-clamps`) ≥ 10 ms somados |
| **30 fps** | 33,3 ms | C ≤ 31 **e** G ≤ 30 (ΔG −18): exige cortar trabalho/espera **do título** na GPU além de tudo o que foi identificado (+6 ms além do otimista) e A06 + A15 com sucesso | Não sustentada | Bloqueada estruturalmente: ≤ 3,8 µs por operação no submit serial a 8.263 operações (o 9800X3D gasta ~5,6 hoje) | **Sem sustentação técnica** com a evidência atual |

## 5. Conclusão quantitativa

- **Com sustentação:** 15 fps em todas as cenas; ~20–21 fps a pé no fim do roadmap; ~16–18 fps dirigindo depois de acabar com o slow mode.
- **Dependem de descobertas:** 20 fps em cena pesada e dirigindo; 25 fps a pé. As descobertas que decidem são os tetos do replay (GPU) e a cobertura de A06 (CPU).
- **Sem sustentação:** 30 fps sustentados sem frame generation. Não prometo. O caminho tecnicamente defensável está no doc 00 (Q10) e depende de duas condições que nenhuma evidência garante hoje: G do título ≤ 30 ms e submit ≤ 31 ms.
