# ASTRA — Resumo executivo

**HEAD:** `6603bd0048534f07e9d186520a97b0e0f13b4a4c` (`docs/rtx4070-findings`). **Rig:** Ryzen 7 5700X, RTX 4070 12 GB, 32 GB, Windows 11. **Meta:** 30 fps reais sem frame generation.

Consolidação de R8, R8-A04, Liberty, R9, R10, R11, R12, R16 e `docs/research`, confrontada com o código. Nenhum código foi alterado, compilado ou executado.

## Veredito

1. **O ponto de partida é ~13 fps na cena pesada (75 ms, 8.263 operações) e ~18 fps na cena de referência a pé (55 ms, histórica).** As duas bases não são comparáveis entre si (perfil e commit não registrados). Uma sessão de medição sem código (G0) as pareia.
2. **Existem dois regimes, com dois gargalos:** na cena pesada, a GPU fica ociosa ~12 ms/frame (a cadeia serial do submit é a provável limitante); na cena de referência, a GPU limita. **Dirigindo, o slow mode dobra todo passe da GPU e é o maior custo isolado.**
3. **O maior problema de estabilidade é o slow mode**, e a hipótese mais barata e mais forte é nova nos estudos como ação: a **fila COPY de texturas que o launcher liga** (`VICTORY_UPLOAD_AHEAD=1`, até 96 MiB em voo) concorrendo com a DIRECT. Ela é testável **ao vivo, no mesmo trajeto**, com `VICTORY_AB` num build release `--features ab`.
4. **A maior alavanca de GPU do R9 está superestimada:** a evidência "3 → 21–25 fps por colocação" já está nos defaults atuais. A VRAM que levels on demand liberaria está **presa por um flicker de folhagem** que obrigou a desligar três mecanismos de memória. E2 religa esse flicker se o árbitro for ligado sem `LEVELS_ON_DEMAND=0`.
5. **Pipelines não explicam o FPS da cena medida** (`making == 0`) nem o slow mode (que é da GPU). Elas explicam **objetos faltando, stalls na primeira demanda e disputa de CPU no streaming.** São frente de estabilidade, com uma contagem barata no G0 decidindo se sobem na fila.
6. **O replay host é a régua de GPU:** ele dá o G puro e os tetos de colocação (`--buffers vram`) e de helpers (`--skip-clamps`, `--skip-hash-passes`) sem o jogo. O R16 fica adiado.
7. **Offloading para a GPU fica fora:** 0–2 ms de serviço transferível; o item mais forte do R12 é, na verdade, uma espera de dependência.

## As cinco primeiras PRs (depois do G0)

| PR | Classe | Conteúdo | Ganho buscado |
|---|---|---|---|
| PR-01 | Estabilidade | Slow mode: admissão da COPY de texturas (A01) ou residência sob pressão (A02) | Dirigindo 8–11 → 13–16 fps |
| PR-02 | FPS | Maior bloco serial do submit: esperas de dependência (A04) ou prova local (A05) | Cena pesada −2 a −4 ms |
| PR-03 | FPS (paralela) | ThinLTO → LTO + CGU=1 (A07) | CPU da ponte −3 a −6% |
| PR-04 | Estabilidade | Prontidão de pipelines (A08) ou flicker de folhagem (A03) | 0 PSO em gameplay; ou ~1–3 GB de VRAM destravados |
| PR-05 | FPS | Segundo bloco serial + resumo por lista em sombra (fundação de A06) | −1 a −3 ms; prova de cobertura |

## Projeção (intermediária, doc 08)

| Cena | Hoje | Depois das 5 PRs | Roadmap completo |
|---|---|---|---|
| Parado / a pé (referência) | 18 fps | 19 | **21** (otimista 25) |
| Dirigindo | 8–11 | **16–17** | 18 (otimista 22) |
| Cena pesada | 13,3 | 15 | 17 (otimista 21) |

**Metas:**
- **15 fps:** sustentada em todas as cenas.
- **20 fps a pé:** sustentada.
- **20 fps dirigindo ou na cena pesada:** depende de descobertas (os tetos do replay e a cobertura de A06).
- **25 fps:** depende de descobertas.
- **30 fps sustentados:** **sem sustentação técnica** com a evidência atual. Exigiria G do título ≤ 30 ms e submit ≤ 31 ms ao mesmo tempo, e na cena pesada esbarra no thread de submissão único.

## Documentos

[01 Consolidação](01-CONSOLIDACAO-DOS-ESTUDOS.md) · [02 Estado atual](02-ESTADO-ATUAL-DO-EMULADOR.md) · [03 Evidências](03-MATRIZ-DE-EVIDENCIAS.md) · [04 Ranking FPS](04-RANKING-GANHOS-FPS.md) · [05 Ranking estabilidade](05-RANKING-GANHOS-ESTABILIDADE.md) · [06 Roadmap](06-ROADMAP-DEFINITIVO.md) · [07 PRs](07-DECOMPOSICAO-DE-PRS.md) · [08 Previsão](08-PREVISAO-DE-DESEMPENHO.md) · [09 Validação](09-VALIDACAO-E-BENCHMARKS.md) · [10 Riscos](10-RISCOS-E-DEPENDENCIAS.md) · [11 Postergadas](11-PROPOSTAS-POSTERGADAS.md) · [12 Cinco primeiras](12-PRIMEIRAS-CINCO-INTERVENCOES.md) · [13 Prompt](13-PROMPT-PRIMEIRA-INTERVENCAO.md) · [Relatório final](RELATORIO-FINAL-ASTRA.md)
