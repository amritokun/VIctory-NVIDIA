# Relatório Técnico — Victory-NVIDIA-V28 (Pirarucu Engine)

**Para:** OpenAI Codex (Desenvolvedor Principal)  
**De:** Agente Auxiliar de Desenvolvimento  
**Data:** 2026-11-28  
**Branch Atual:** `experimental/engine-reconstruction`  
**Base Preservada:** `b104c44`  
**Commit de Referência:** `23fadcf` (document final stabilization validation)

---

## 1. Visão Geral do Projeto

O **Victory-NVIDIA-V28** (futura **Pirarucu Engine**) é uma *compatibility layer* que executa títulos Xbox Series nativamente no Windows, otimizada para GPUs NVIDIA RTX. O projeto é um fork do **foxhound** (readmet3xt-lab), que por sua vez deriva do **VIctory** original (Marvisak) e múltiplos forks comunitários.

### Arquitetura Principal

```
┌─────────────────────────────────────────────────────────────────┐
│                    VICTORY ARCHITECTURE                         │
├─────────────────────────────────────────────────────────────────┤
│  Apps Layer                                                     │
│  ├── victory (CLI principal: play, translate, warm, replay)    │
│  └── tools (launcher, benchmarks, validação)                   │
├─────────────────────────────────────────────────────────────────┤
│  Core Crates                                                    │
│  ├── victory-gpu      — D3D12.X → Host D3D12 (maior crate)     │
│  ├── victory-shader   — Tradutor DXBC → DXIL + IR              │
│  ├── victory-pipeline — Cache de shaders/PSO                   │
│  ├── victory-hle      — High-Level Emulation (Xbox APIs)       │
│  ├── victory-loader   — PE/COFF loader                         │
│  ├── victory-pe       — Parsing de PE                           │
│  ├── victory-formats  — Formatos de container Xbox             │
│  ├── victory-game     — Lógica específica do título            │
│  └── victory-core     — Config, logging, utilitários           │
└─────────────────────────────────────────────────────────────────┘
```

### Estado Atual (Checkpoint 2026-11-28)

| Métrica | Valor |
|---------|-------|
| **FPS Renderizado** (abertura) | 26-30 FPS (33-38 ms/frame) |
| **Frame Generation** | 2x a 6x (DLSS FG) |
| **Device Losses/Crashes** | Nenhum nas corridas medidas |
| **Baseline Anterior** (Series S, 720p→1080p) | 15-17 FPS |
| **Hardware de Teste** | RTX 5070 12GB / RTX 3060 12GB |

---

## 2. Histórico de Desenvolvimento e Checkpoints

### Commits Principais (Recentes → Antigos)

| Commit | Data | Descrição |
|--------|------|-----------|
| `23fadcf` | 2026-11-28 | Document final stabilization validation |
| `906222b` | 2026-11-28 | Update launcher hash for final diag build |
| `1ca0fc1` | 2026-11-28 | Document stabilization validation results |
| `920171e` | 2026-11-28 | Add conservative D3D12 compatibility fallbacks |
| `fceac6b` | 2026-11-28 | Harden isolated gameplay launcher |
| `f31ad08` | 2026-11-28 | Harden Streamline DLSS diagnostic ABI |
| `d73a197` | 2026-11-28 | Batch normalized shader equivalence dispatches |
| `4ee115f` | 2026-11-28 | Preserve distinct release and diag build backups |
| `62ac140` | 2026-11-28 | Fix non-interactive launch mode |
| `4a40444` | 2026-11-28 | Test: isolate long-running shader regressions |
| `85a0eb9` | 2026-11-28 | Tools: add DXC shader optimization lab |
| `da7979c` | 2026-11-28 | Bench: measure DXC Card Compare pipeline |
| `9b5de7e` | 2026-11-28 | Test: isolate permlane shader cases |
| `88b3ca3` | 2026-11-28 | Shader: add opt-in DXC host compiler |
| `22f4546` | 2026-11-28 | **Cache: serialize concurrent shader conversions (ÚNICA OTIMIZAÇÃO APROVADA)** |
| `b104c44` | 2026-11-28 | Docs: consolidate autonomous optimization validation (BASE PRESERVADA) |
| `f043982` | 2026-11-28 | Replay: validate Phase A batch fallback |
| `314ae7c` | 2026-11-28 | Card compare: preserve hash reduction order while unrolling |

### Fases de Otimização Executadas

| Fase | Status | Resultado |
|------|--------|-----------|
| **Fase A** — Replay/Batch Clamps | ✅ Concluída | Fallback transacional implementado; **nenhum ganho real** na captura testada (181 clamps sem consumidores agrupáveis) |
| **Fase B** — Card Compare | ✅ Concluída | `[unroll]` testado e **rejeitado** (-0.23% a -0.13%, dentro da variação) |
| **Fase B.1** — Validação Real Card Compare | ✅ Concluída | Benchmark direto na RTX 3060 (100 amostras); hashes bit-a-bit iguais; sem ganho robusto |
| **Fase C/C.1** — ExecuteIndirect/Clamps | 🔍 Auditada | Código já possui batching, budgets, barreiras; **nenhuma otimização aprovada** (ganhos sintéticos apenas) |
| **Fase D/D.1** — Descritores/CPU/Sync | 🔍 Auditada | Gargalos identificados (mutex global, locks), mas **risco alto** sem prova de ordenação |
| **Fase E/E.1** — Compute/DXIL/Shaders | 🔍 Auditada | `[unroll]` rejeitado; DXC/SM6.x não disponível; Wave32 não implementado |
| **Fase F/F.1** — RAM/VRAM/Recursos | 🔍 Auditada | Pools existentes; sharding de allocator **rejeitado** (risco alto) |
| **Fase G** — Integração | ✅ Concluída | **Nenhuma nova otimização** para combinar; apenas correções de integridade |

---

## 3. Implementações Existentes Validadas

### ✅ Otimização Aprovada: Serialização de Conversões Concorrentes de Shader (`22f4546`)

**Arquivo:** `crates/victory-pipeline/src/cache.rs`

```rust
// CacheKey-coordination lock usando Weak<Mutex<()>>
// - Evita traduções duplicadas quando múltiplos workers pedem o mesmo shader
// - Chaves distintas continuam convertendo em paralelo
// - Pruning automático após 64 chaves (previne leak de locks)
```

**Testes Passados:**
- `cargo test -p victory-pipeline cache::tests` — 8 testes (incl. 8 threads, 1 conversão efetiva)
- Benchmark sintético: 13.7ms (chave igual, 1 conversão) vs 100.6ms (64 chaves distintas)

### ✅ Fase A: Fallback Transacional de Batch Clamps (`f043982`)

**Arquivos:** `crates/victory-gpu/src/replay/edit.rs`, `play.rs`, `tests/replay.rs`

- Preserva `Indirect` sem lote aberto
- Se `clamps` encontrados mas `jobs == 0` → devolve lista original intacta
- Contadores: `original`, `grouped`, `preserved`, `discarded`
- `Report::valid` impede experimento inválido ser tratado como ganho

### ✅ Shader Compiler: Permlane Isolation & VALU Regression Isolation

**Arquivos:** `crates/victory-shader/src/emit/permlane_tests.rs`, `valu_tests.rs`

- 32 combinações hardware + 32 WARP isoladas em subprocessos
- Timeout configurável: `VICTORY_PERMLANE_TIMEOUT_MS` (default 10s)
- Testes VALU longos (normalized buffer) isolados por formato
- 2 formatos truncados (16.21s), 6 quocientes (99.73s) — 10-bit levou ~33s mas completou

### ✅ DXC Host Compiler Opt-in (`88b3ca3`)

- DXC oficial v1.9.2609 em diretório temporário isolado
- Selecionado apenas por variáveis de ambiente (`VICTORY_DXC=1`)
- Tradutor interno permanece fallback padrão
- Validado com `dxv.exe` → "Validation succeeded"

### ✅ Compatibilidade D3D12 Conservadora (`920171e`)

**Arquivo:** `crates/victory-gpu/src/device.rs`

- `CheckFeatureSupport` forwarding para Shader Model e Options 1-19
- `DispatchMeshX` indireto via caminho `ExecuteIndirect` existente
- Layouts desconhecidos rejeitados com diagnóstico

### ✅ Launcher Hardened (`fceac6b`, `62ac140`)

- Seleção explícita Release/DIAG para perfil B
- Bloqueio por PID (evita execuções simultâneas A/B)
- `-SelfTest` e `-SelfTestStreams` passam sem iniciar jogo
- Modo não-interativo corrigido

---

## 4. Binários e Hashes de Referência (Checkpoint Atual)

### Build Final de Estabilização (working tree não commitado)

| Perfil | Caminho | Tamanho | SHA-256 |
|--------|---------|---------|---------|
| **Release** | `target/release/victory.exe` | 11.520.512 bytes | `8B6E444CF76837C659920723473DCCB45473E345BD823F643A95D0036393BD5D` |
| **DIAG** | `target/diag/victory.exe` | 16.087.040 bytes | `098E15C38138BDECAE00EF3324CAB98F63B3281604E12D20B47CC3131D554FC5` |

### Builds Anteriores Preservados

| Checkpoint | Pasta | Release SHA-256 | DIAG SHA-256 |
|------------|-------|-----------------|--------------|
| Deep Opt | `artifacts/deep-opt-20261128/before-build/` | `9AD6B021BDF59D83AB636B69A17DD8E8BBA78C997E4DED2C9B6A54BDEA19C835` | `8A4ACE1F4D25C320D2A90D3899AD673349CBE8F641975D373F2C5A7119EA21F4` |
| Compatibility | `artifacts/compatibility-20261128/before-build/` | — | — |
| Stabilization Backup | `artifacts/stabilization-build-backup-20261128-1800/` | `7B3F7C73CC4684CB7786616C7AD2EC37515B20E6782DEFAEAAC3ACABC0795C7E` | `A676F549586AAA8A1FCE4974924DC5D8401AB9B7B441A156FCCCF0C347480EE4` |

### Hashes do Engine Master Report (commit `22f4546`)

| Binário | SHA-256 |
|---------|---------|
| `target/release/victory.exe` | `00D00BDBAAA43F87689C97ADACB034CB4BB6A833FB9E2004B319BE759C672A45` |
| `target/diag/victory.exe` | `2C4ECDF363048411ADB36208BD39875BED829D3EFC84A75A12F4892F5F8C95B1` |

---

## 5. Testes e Validação — Estado Atual

### ✅ Testes Aprovados

| Suite | Release | DIAG | Observações |
|-------|---------|------|-------------|
| `victory-gpu` | 462 passed / 37 ignored | 518 passed / 37 ignored | Inclui regressões focadas |
| `victory-pipeline` | 8 passed (cache) | — | Serialização concorrente |
| `victory` (binário) | 29 passed | 29 passed | Integração completa |
| WARP | 13/13 | 13/13 | Hardware virtual |
| Replay D3D12 | 1/1 | — | Imagem/hash `4aaec8b6` |
| Shader runner (batched) | 294 passed / 0 failed / 5 ignored | — | Caso `(50,10,false)` passou HW+WARP |

### ⚠️ Testes Limitados / Não Aprovados

| Suite | Status | Detalhes |
|-------|--------|----------|
| `victory-shader` completa | **Não promovida** | 292 passed, 1 falhou (formato 10-bit idx 4, timeout dispatch), 5 ignored |
| `cargo test --workspace` | **Interrompido** | Ausência de progresso observável; não contado como aprovação |
| `SelfTestGpu` | **Falha controlada** | Timeout em `slDLSSGetOptimalSettings` (SDK nativo, não regressão) |
| PSNR isolado | **Não usado** | Não promovido como prova de equivalência funcional |

---

## 6. Problemas Conhecidos e Bloqueios Técnicos

### 🔴 Críticos (Bloqueiam Gameplay Real)

| Problema | Descrição | Impacto |
|----------|-----------|---------|
| **Sem Ray Tracing** | `VICTORY_BVH_BUILDER=1` liga, mas lento e com picture quebrada | Estimativa de luz indireta no lugar |
| **Frame Generation + VRAM** | Launcher reserva 20% do budget; se ligado no menu em 12GB cheio, pode ficar irregular | Memória compartilhada insuficiente |
| **Frame Generation só com foco** | ~1s após mudança antes de gerar frames | UX limitada |
| **Primeiro run stutter** | Driver compila pipelines; warm-up necessário | Primeira execução ~14 FPS |

### 🟡 Médios (Gargalos Identificados, Não Resolvidos)

| Área | Gargalo | Risco de Mudança |
|------|---------|------------------|
| `memory::ready` | Mutex global para arenas/directory/landings | Particionar sem prova de ordenação → memória incoerente |
| `descriptor::sync_heaps` | Lock durante varredura + agregação | Reduzir lock exige preservar slots dinâmicos e ordem de publicação |
| `host/card_steps.rs` | Planejamento dependente de ranges/cópias/épocas | Paralelização pode alterar dependências |
| Pipeline creation | Método desconhecido em `device.rs` → `E_NOTIMPL` fallback | Responder sucesso sem criar PSO seria incorreto |

### 🟢 Menores / Diagnósticos

- `Skip Hash Passes` — Apenas diagnóstico (remove 666 dispatches, não é otimização)
- `Merge Barriers` — Reduz chamadas (1137 unidas), mas ganho não promovido sem validação de cena
- `VICTORY_SEND_CHANGED=1` — Piorou caminho medido + regressões gráficas documentadas → **desativado**
- Wave32/FP16 — Não implementados sem prova de equivalência para hashes, atomics, branches
- Optical Flow — Não implementado

---

## 7. Oportunidades de Otimização (Priorizadas)

### 🥇 Prioridade Alta — Validação Necessária

| Oportunidade | Esforço | Risco | Próximo Passo |
|--------------|---------|-------|---------------|
| **Profiling Nsight autorizado** | Médio | Baixo | Identificar hotspots reais de CPU/GPU no jogo |
| **Captura com consumidores Indirect agrupáveis** | Alto | Baixo | Fase A mostrou fallback; precisa captura real urbana |
| **DXC/SM6.x em produção** | Médio | Médio | Testar com `VICTORY_DXC=1` em gameplay real |
| **Wave32 para redução de hash** | Alto | Alto | Requer prova de equivalência semântica (ordem de hash) |
| **Sharding de allocator (memory::ready)** | Alto | Alto | Requer prova de ordenação + testes de estresse |

### 🥈 Prioridade Média — Melhorias de Infraestrutura

| Oportunidade | Esforço | Risco | Próximo Passo |
|--------------|---------|-------|---------------|
| **Pipeline warm-up distribuído** | Médio | Baixo | `victory warm` já existe; paralelizar mais |
| **Shader cache persistente cross-run** | Baixo | Baixo | Já content-addressed; validar hit rate em runs longos |
| **Descriptor heap pooling otimizado** | Médio | Médio | `sync_heaps` lock é gargalo conhecido |
| **Frame pacing adaptativo** | Médio | Baixo | Integrar com `VICTORY_FPS_CAP` existente |

### 🥉 Prioridade Baixa — Experimentais

- Optical Flow para frame generation
- MFG Unlocker integration testing (RTX 20/30)
- FSR 3 frame generation path validation
- Linux/Proton support (experimental em `docs/linux-proton.md`)

---

## 8. Próximos Passos Recomendados

### Imediato (Esta Semana)

1. **Autorizar profiling Nsight** — Identificar hotspots reais sem especulação
2. **Obter captura de cena urbana** — Fase A/B precisam de consumidores `Indirect` reais
3. **Validar `victory-shader` suite completa** — Resolver timeout do formato 10-bit (idx 4)
4. **Testar `VICTORY_DXC=1` em gameplay** — DXC validado em bench sintético, não em produção

### Curto Prazo (2-4 Semanas)

5. **Implementar captura automatizada de replay** — Para validar otimizações em cenas reais
6. **Resolver `SelfTestGpu` timeout** — Investigar `slDLSSGetOptimalSettings` (0x0 size warning)
7. **Otimizar `memory::ready` mutex** — Com prova de ordenação (ex: lock-free ring buffer por arena)
8. **Benchmark `descriptor::sync_heaps` com instrumentação** — Isolar custo real do lock

### Médio Prazo (1-2 Meses)

9. **Wave32 implementation** — Se prova de equivalência for estabelecida
10. **DXC como padrão opcional** — Após validação em gameplay real
11. **Frame generation memory budget dinâmico** — Baseado em uso real de VRAM
12. **Pipeline creation path real** — Substituir `E_NOTIMPL` fallback

---

## 9. Métricas de Sucesso para Próxima Rodada

| Métrica | Target | Como Medir |
|---------|--------|------------|
| **FPS Renderizado (abertura)** | ≥ 30 FPS sustentado | F3 stats panel + logs |
| **Frame Generation 4x estável** | Sem memory pressure em 12GB | VRAM usage < 10.5GB |
| **Shader cache hit rate** | > 95% após warm-up | `VICTORY_PIPELINE_BOOK=1` logs |
| **Pipeline creation stalls** | < 5ms p99 | Nsight GPU trace |
| **Zero device losses** | Mantido | Crash logs + 24h stress test |
| **victory-shader suite** | 100% passed | `cargo test -p victory-shader` |

---

## 10. Arquivos-Chave para Próximas Implementações

### Core Rendering Path
- `crates/victory-gpu/src/draw.rs` (277K) — Preparação de draws, bindless, tabelas
- `crates/victory-gpu/src/host.rs` (544K) — Host command recording, submission
- `crates/victory-gpu/src/indirect/` — ExecuteIndirect, batching, card compare
- `crates/victory-gpu/src/descriptor.rs` (101K) — Descriptor heap management

### Shader Pipeline
- `crates/victory-shader/src/emit/` — Emissão DXIL, permlane, VALU tests
- `crates/victory-shader/src/ir.rs` (86K) — IR do tradutor
- `crates/victory-pipeline/src/cache.rs` (12K) — Cache de shaders/PSO

### Memory & Resources
- `crates/victory-gpu/src/memory.rs` (54K) — Arenas, readiness, mutex global
- `crates/victory-gpu/src/shadow.rs` (270K) — Shadow memory, write-combined
- `crates/victory-gpu/src/resource.rs` (205K) — Heaps, resources, residency

### Diagnostics & Replay
- `crates/victory-gpu/src/replay/` — Capture/replay infrastructure
- `apps/victory/src/play.rs` (60K) — Launcher, settings, Streamline/DLSS
- `tools/gameplay-launcher.ps1` — Launcher isolado para validação

---

## 11. Conclusão

O projeto está em **estado estável e funcional** com:
- ✅ 26-30 FPS renderizado na abertura (Series X, 1440p, DLSS Quality)
- ✅ Frame Generation 2x-6x funcionando
- ✅ Zero device losses/crashes nas corridas medidas
- ✅ Fallbacks conservadores preservando compatibilidade NVIDIA/AMD/Intel
- ✅ Testes unitários e de integração passando (exceto `victory-shader` completa)

**Porém:** Não há **ganho real de FPS comprovado além das correções de integridade** (Fase A) e benchmarks sintéticos. Todas as hipóteses de otimização (Wave32, DXC, sharding, parallelização) foram **rejeitadas ou mantidas como diagnóstico** por falta de:
1. Profiling Nsight autorizado/disponível
2. Captura com consumidores agrupáveis reais
3. Validação manual de gameplay
4. Prova de equivalência semântica para transformações arriscadas

**Recomendação principal:** Priorizar **profiling real em gameplay** (Nsight + captura urbana) antes de qualquer nova otimização. A base técnica está sólida; faltam dados de produção para direcionar o esforço.

---

**Fim do Relatório**  
*Gerado em modo análise — nenhuma modificação realizada*