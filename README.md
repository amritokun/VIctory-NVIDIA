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