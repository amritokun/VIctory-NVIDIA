# VIctory-NVIDIA — fork experimental (PT-BR)

> Este é um **fork experimental** do [VIctory-NVIDIA](https://github.com/trustno1-coder/VIctory-NVIDIA).
> English version: [README.en.md](README.en.md).

## O que é

Um recompilador e camada de compatibilidade que tenta executar, em placas NVIDIA
sobre Direct3D 12 no Windows, um título de console Xbox Series traduzindo seus
programas de GPU. **Não é um emulador completo, não é oficial e não tem relação
com o fabricante do jogo.**

- **Upstream e origem:** [trustno1-coder/VIctory-NVIDIA](https://github.com/trustno1-coder/VIctory-NVIDIA),
  derivado de foxhound, de VIctory (Marvisak) e de outros forks listados em [CREDITS.md](CREDITS.md).
- **Licença:** GPL-3.0-or-later, como o upstream. Veja [LICENSE](LICENSE).
- **Histórico de autoria:** preservado. Trabalho upstream não é atribuído a este fork.

## O que este repositório NÃO contém

- Nenhum arquivo do jogo: executáveis, containers, assets extraídos, shaders extraídos ou dumps.
- Nenhum SDK proprietário, chave, token ou DLL de fabricante (NVIDIA DLSS/Streamline, AMD FidelityFX).
- Nenhum perfil com caminhos pessoais: só exemplos com marcadores (`profiles/*.example.json`).

Para executar qualquer coisa, você precisa obter o título **por meios próprios e legais**
(seu próprio dump) e fornecer os arquivos localmente. Este projeto não distribui,
não indica fontes e não ajuda a obter conteúdo protegido.

## Estado atual (honesto)

- **Baseline medida:** mediana de **29,3 FPS** numa cena de teste (run diagnóstica
  `r-20261128-210000`, cache aquecido, 3.878 frames, identidade do build verificada).
  É uma medição de um ambiente, não um benchmark nem fidelidade de console.
- **Render ainda incompleto:** a telemetria mostra draws descartados. Parte deles vem
  de quatro pipelines de shaders wave64 que o tradutor ainda recusa.
- **Gap atual de sincronização LDS:** para traduzir wave64 como duas wave32 no
  host, as duas metades precisam ordenar acessos a LDS dentro do mesmo grupo. A
  prova de ordenação falha para grupos acima de 32 threads com escritas em
  branches por lane. Decisão de semântica pendente (barreira de grupo *versus*
  ordenação por exchange).
- **RT bloqueado:** o builder de BVH é experimental e a tradução dos programas que
  percorrem as estruturas está incompleta. Está desligado por padrão
  (`VICTORY_BVH_BUILDER`).
- **Não há suporte completo, RT funcional nem fidelidade de console.**

## Progresso (barras)

Percentuais são estimativas de progresso medido nos testes; não são benchmark.

| Conquista | Progresso |
|---|---|
| Build limpo do upstream reproduzível | ██████████ 100% |
| Diagnostics BASIC e identidade da execução (PASS) | ██████████ 100% |
| Cache de pipelines (sem criação durante a cena após o livro) | █████████░ 90% |
| FPS parado com cache pronto (27 a 32 medido) | █████████░ 90% |
| FPS em movimento acima de 30 (22 a 26 medido) | ████████░░ 75% |
| Medição de GPU por passe (build pronta, teste pendente) | █████░░░░░ 50% |
| Comparação com commits do upstream (em andamento) | ██░░░░░░░░ 25% |
| Imagem sem piscar nem textura quebrada na cena | █░░░░░░░░░ 10% |
| Shaders Wave64 prioritários traduzidos | █░░░░░░░░░ 10% |
| Ray tracing habilitado | ░░░░░░░░░░ 5% |
## Nosso trabalho

Legenda: **UPSTREAM** = já existia no upstream · **ADAPTADO** = upstream modificado ·
**IMPLEMENTADO NESTE FORK** = novo aqui · **PLANEJADO** = ainda não feito.

| Área | Status | Onde |
| --- | --- | --- |
| Tradução, runtime, Direct3D 12, loader | UPSTREAM | `crates/` (base) |
| Telemetria Victory Diagnostics (nível BASIC) | IMPLEMENTADO NESTE FORK | `crates/victory-gpu/src/diag.rs` (feature `diagnostics`) |
| Ganchos de diagnóstico no caminho de draw/dispatch | ADAPTADO | `draw.rs`, `pipeline.rs`, `pipeline/make.rs`, `host.rs` |
| Workbench headless (launcher core, sem interface) | IMPLEMENTADO NESTE FORK | `launcher/core/` |
| Esquemas JSON de perfil e relatórios | IMPLEMENTADO NESTE FORK | `launcher/schemas/` |
| Testes do lowering wave64 (incl. probe offline ignorado) | IMPLEMENTADO NESTE FORK | `crates/victory-shader/src/emit/wave64_tests.rs` |
| Divisão wave64 em duas wave32 com exchange cross-half | UPSTREAM (parcial) | `crates/victory-shader/src/emit/lower.rs` |
| Sincronização LDS entre duas wave32 | PLANEJADO | — |
| Documentação bilíngue e política de publicação | IMPLEMENTADO NESTE FORK | `README*.md`, `docs/` |
| Ray tracing funcional | PLANEJADO | bloqueado |

## Como compilar

Requisitos: Windows 10/11 x64, Rust `1.98.1` (fixado em `rust-toolchain.toml`) e
Visual Studio Build Tools com C++.

```powershell
cargo build --release -p victory
```

O executável sai em `target\release\victory.exe`.

## Como executar os testes (sem o jogo)

```powershell
cargo test -p victory-shader wave64
cargo test -p victory-gpu --features diagnostics
cargo test -p victory-launcher-core
```

O probe offline de tradução (ignorado por padrão) traduz um container **que você
fornece** e imprime o motivo de recusa wave64. Ele não roda o jogo:

```powershell
$env:WAVE_PROBE = "<caminho-para-seu-container>"; $env:VICTORY_WAVE_WHY = "1"
cargo test -p victory-shader wave_probe -- --ignored --nocapture
```

## Diagnostics e Workbench

- **Victory Diagnostics (BASIC):** contadores e um `telemetry.jsonl` por sessão, com
  identidade do build (SHA-256), hashes de configuração e contabilidade de draws.
  Detalhes em [docs/DIAGNOSTICS.md](docs/DIAGNOSTICS.md).
- **Workbench headless:** prepara um run numa pasta exclusiva, grava manifesto,
  inspeciona o cache (somente leitura), reconcilia o ambiente efetivo e gera
  relatórios. Sem interface. Veja [docs/FORK-ARCHITECTURE.md](docs/FORK-ARCHITECTURE.md).

## O que mudou depois do fork (registro honesto)

Esta seção conta o que foi **testado de verdade**, na ordem em que aconteceu, com
os números e as limitações de cada medição. Não é um benchmark controlado: foram
várias execuções, algumas com binários e configurações diferentes. Quando a
comparação não é limpa, dizemos.

**Máquina:** NVIDIA GeForce RTX 5070 Ti (16 GB), driver 621.40, Windows 11 (build 10.0.26300). Os números são de uma única máquina e não devem ser tratados como valores de referência.
os números como valores de referência.

### Linha do tempo medida

| # | Cenário | Resultado medido | O que isso significa |
| --- | --- | --- | --- |
| 1 | Menu, 150 s, sem cache de pipelines | ~30 FPS, 13 draws/frame | Só menu. **Não comparável** com cena. |
| 2 | Cena, cache frio (primeira execução) | mediana **1,5 FPS** (0,9–1,9); 450–760 pipelines compilados *durante* o jogo; 1.250–2.700 draws descartados por frame | O gargalo era compilar pipelines em tempo de jogo. |
| 3 | Mesma cena com livro de pipelines (`VICTORY_PIPELINE_BOOK=1`) | mediana **7,9 FPS** (12 amostras); 0 pipelines compilados em jogo | Ganho de 1,5 → 7,9 FPS vindo só do cache. Confirmou a hipótese de que a queda de FPS na primeira execução era cache frio, e não código. |
| 4 | Teste A/B de `VICTORY_LEAVE_OUT` (padrão do launcher × vazio) | **23,7** × **24,8** FPS | Diferença dentro do ruído nessas amostras. Deixar de fora névoa de calor e decals não mudou o FPS medido nesta cena. |
| 5 | Run final de diagnóstico (identidade PASS, contabilidade PASS) | mediana **29,3 FPS** sobre 3.878 frames; cache aquecido (88.564 pipelines conhecidos) | Melhor medição registrada, com build verificado. Encerrada à força após a coleta. |

### O que essas medições **não** mostram

- **Não é fidelidade de console.** O render continua incompleto: a telemetria
  mostra draws descartados, e parte deles vem de quatro pipelines wave64 que o
  tradutor ainda recusa.
- **Os números não são de uma mesma configuração.** As execuções 2 a 4 foram feitas
  em momentos diferentes, com binários e variáveis que mudaram. A execução 5 usou o perfil de diagnóstico com `VICTORY_LEAVE_OUT` **vazio**, ou seja,
  sem o corte de fidelidade que o launcher padrão aplica para ganhar FPS.
- **FPS é média de amostras com ≥100 draws por frame.** Menus e telas de carregamento
  foram excluídos das medianas.
- **Uma cena, uma máquina.** Não há mais de um hardware testado.

### O que foi implementado neste fork (testado)

- **Victory Diagnostics (BASIC):** telemetria por sessão com identidade do build
  (SHA-256), hashes de configuração e contabilidade de draws. Mede o que o tradutor
  decide; não é um perfilador de GPU. Custo medido em teste sintético: ~30 µs por frame.
- **Workbench headless:** prepara e reconcilia runs, sem interface. A reconciliação
  de identidade passou (`identity PASS`) na run 5.
- **Testes:** launcher-core 68; wave64 25 (1 probe offline ignorado); gpu com
  diagnostics 628 (44 ignorados). Todos passam na árvore deste fork.

### O que tentamos e **não** funcionou (ainda)

- **Quatro pipelines wave64 prioritários** continuam recusados. O tradutor já divide
  um programa wave64 em duas wave32 com troca entre as metades, mas a prova de
  ordenação de LDS falha quando o grupo tem mais de 32 threads com escritas em
  branches por lane. **Lacuna atual:** falta decidir a sincronização entre as duas
  wave32 (barreira de grupo *ou* ordenação por exchange). Nenhum patch foi aplicado
  nessa frente; o patch foi suspenso.
- **Ray tracing:** bloqueado. O builder de BVH é experimental, e a tradução dos
  programas que percorrem as estruturas está incompleta. Desligado por padrão.

### O que mudamos em relação ao upstream

- Adicionamos Diagnostics e Workbench, documentação bilíngue e os testes acima.
- Trocamos os rótulos de identificadores de container da tabela de diagnóstico
  `walls census` por rótulos neutros. **Efeito:** esse diagnóstico específico deixou
  de identificar as classes de cull; os contadores ficam zerados. Não afeta a tradução.
- O README original do upstream foi preservado sem alteração em `docs/upstream/`.
- O upstream tem identificadores de container em outros arquivos e no histórico
  anterior a este fork. Ainda não foram removidos (ver `CONTRIBUTING.md`).
## Limitações

- Só Windows, só NVIDIA testado.
- Sem suporte oficial de nenhum fabricante.
- Muitas variáveis `VICTORY_*` são experimentais; várias alteram fidelidade para ganhar FPS.
- A medição de 29,3 FPS não representa a experiência de console.

## Como contribuir

Leia [CONTRIBUTING.md](CONTRIBUTING.md) e [SECURITY.md](SECURITY.md). Nunca envie
arquivos do jogo, logs com caminhos pessoais ou containers extraídos.

## Licença e créditos

GPL-3.0-or-later. Veja [LICENSE](LICENSE) e [CREDITS.md](CREDITS.md).
