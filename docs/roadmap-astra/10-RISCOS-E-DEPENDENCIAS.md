# 10 — Riscos e dependências

## 1. Grafo de dependências

```
P0 (RAM estável, link)  ──►  G0  ──┬─►  PR-01 (A01 | A02)  ─────────────┐
                                   ├─►  PR-02 (A04 | A05)  ──►  PR-05 (C1 em sombra) ──► PR-07 (C2) ──► PR-12 (A15)
                                   ├─►  PR-03 (A07)  [independente]
                                   └─►  PR-04 (A08 | A03)
A03 (flicker) ──► A14 (reinvestir VRAM)      A02 ──► A14, A13 (GPU_UPLOAD consome a mesma folga)
A08 (preload honesto) ──► A16 (recusas: recompila) ──► A17 (wave64/mesh)
A11 (invalidação seletiva) deve vir antes de ciclos frequentes de mudança no tradutor
Replay (captura de G0) ──► todos os PRs de GPU (A12, A14, A16, A17)
```

## 2. Conflitos de arquivo (merge)

| Região | PRs que tocam | Regra |
|---|---|---|
| `host.rs` `Host::submit` (8669–9300) | A04, A05, A06, A15 | Sequencial, nunca dois abertos ao mesmo tempo. A15 sozinho. |
| `host.rs` `Batch` (12300–12800) | A05, A06 | A05 primeiro; A06 faz rebase. |
| `shadow.rs` refresh (6240–6450) | A05 (P04), A06 (C2), A13 (diff fundido) | Nesta ordem. |
| `shadow.rs` limites (350–700), `host/vram.rs` | A02, A14 | A02 primeiro. |
| `texture/ahead.rs` | A01 | Isolado. |
| `pipeline/make.rs`, `library.rs`, `warm.rs`, `known.rs` | A08, A09, A10 | Sequencial dentro da frente de pipelines. |
| `victory-shader/**` | A16, A17 | Cada um muda o fingerprint L1 → preload. |
| `Cargo.toml` | A07 | Não muda o `Cargo.lock`. |
| `apps/victory/src/play.rs` `SETTINGS` | Promoções de padrão | Um commit por promoção. |

## 3. Matriz de riscos

| Risco | Onde | Prob. | Impacto | Detecção | Mitigação |
|---|---|---|---|---|---|
| Dados obsoletos (corrupção silenciosa) | A04, A05 (P04), A06, A13 | Média | Alto | `VICTORY_UPCOPY_CHECK`, modos `_CHECK`, sombra com diff de bytes | Sombra antes de ativar; uma classe por vez |
| Deadlock / fence não enviada | A15, A04 (se mexer na espera), A06 | Baixa–média | Muito alto | Injeção de falhas; timeline | Token de fence só depois de Execute+Signal; nunca esperar sob lock |
| Thrash de VRAM | A02, A14, A13 | Média | Alto (stutter) | Linha E1; local > orçamento por mais de 5 s | Reserva, histerese, espera crescente (E4 já tem) |
| Pop-in / textura atrasada | A01, A03, A14 | Média | Médio | Contagem de slots mostrados com atraso; posições fixas | Limite de atraso no P95 |
| Flicker reintroduzido | **Ligar o árbitro sem `LEVELS_ON_DEMAND=0`** | **Alta** | Médio | Visual | Sempre explícito até A03 |
| Ganho falso por omissão | A16 adiado, `LEAVE_OUT`, RT desligado | Certa (já existe) | Médio | Contagens iguais entre braços | Documentar o débito; A16 no PR-09 |
| UB exposto por LTO | A07 | Baixa | Alto | Testes em release com LTO | Não promover se algo falhar só com LTO |
| Prontidão de PSO custando commit | A08 (Z3/Z7) | Média | Médio | Linha E1 | Orçamento de pré-materialização |
| Workers limitados atrasando PSO | A09 | Média | Médio | Draws descartados | Limitar só o especulativo |
| Cache L1 invalidado para todos | A16, A17, mudanças em `victory-shader` | Certa | Médio | — | Agrupar mudanças de tradutor; A11 |
| Baseline errada (perfil, link, RAM) | Todos | Média | Muito alto | Checklist do G0 | P0 + registro de covariáveis |
| Ganho de CPU que não chega ao frame | A04–A07, A15 | Alta em B0 | Médio | Replay (G) | Reavaliar nos gates |
| Slow mode com causa externa ao VIctory | A01/A02 | Baixa–média | Alto | Os dois ramos sem efeito | Uma captura Nsight dirigida; não bloquear o plano |

## 4. Riscos do plano como um todo

1. **B1 ser GPU-crítico de verdade** (replay G ≈ 63): as PRs de CPU valeriam ~0 na cena pesada. Mitigação: o G0 decide antes de qualquer PR de CPU, e o ramo PR-02C existe.
2. **O slow mode não existir mais no HEAD** (corrigido de passagem por alguma mudança de 26–29/11): o PR-01 some e a frente de pipelines sobe.
3. **A família A04 já estar esgotada pelo `GPU_RO_SKIP`:** então o PR-02 é A05, de ganho menor.
4. **A06 sem cobertura** (a lição da V2): a maior alavanca estrutural de CPU desaparece, e o teto de B1 fica perto de 15–16 fps.
5. **O hardware (RAM instável, link x8) contamina tudo:** nada vale sem P0.
