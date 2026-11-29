# 08 — O primeiro ataque

> **Atualização de 29/11/2026:** por decisão do desenvolvedor, o V1 não espera mais o M0-R. Os critérios abaixo ficam como referência histórica. O prompt em vigor é o doc 10, que mede pelo próprio V1 (linha de memória e um par de partidas, switch desligado/ligado).

## Escolha

**Primeiro ataque: discriminação de barramento e residência (M0-R), um experimento diagnóstico curto. Se ele confirmar a hipótese, a primeira intervenção de código é V1, o árbitro de VRAM por calor (levels on demand por pressão e prioridade de residência) para a classe 12 GB.**

Escolho um experimento antes do código porque a decisão entre os três caminhos possíveis (V1, H1 ou C1) depende de **um número que ninguém mediu**: a vazão de leitura PCIe da GPU durante os passes do título. Esse experimento:

- não exige código novo (usa switches e instrumentos que já existem no HEAD);
- tem duração limitada (1 a 2 dias de rig);
- leva a uma decisão binária com critério numérico definido antes da medição.

Não é um "medir tudo" genérico (o R0 da auditoria anterior): é dirigido a uma hipótese, H-BUS (doc 04 §2).

## O experimento M0-R

**Passo 0: link (V0).** Sob carga, `nvidia-smi --query-gpu=pcie.link.gen.current,pcie.link.width.current --format=csv -lms 1000`. Se der x8:

1. confirmar que a placa está no slot primário ligado à CPU;
2. limpar e reassentar;
3. no BIOS, deixar o slot em Gen3 e sem bifurcação;
4. medir de novo.

Registrar o resultado. **Toda medição abaixo é repetida na largura final**, e o estado x8/x16 é covariável obrigatória.

**Passo 1: baseline E0 no HEAD.**
- Condições: build release e perfil fixo (Series S, DLSS performance, FG desligado), conferido no F1 antes de cada run. Segundo processo (o primeiro reinicia depois de ~30 s, relatório §12). RAM estável (relatório §9: nenhuma medição vale com a RAM instável).
- Janelas: 2 min a pé na cena pesada, mais um trajeto dirigindo com início por tecla.
- Coletar, sem código novo:
  - linhas por frame e por 5 s do host: `preparing per frame` com a divisão dos refreshes, `video_memory` local e não local, cópias recusadas (`CARD_REFUSED`, `shadow.rs:584`), espaço de janelas no card e `tiles::STATS`;
  - `VICTORY_TIMELINE` em uma janela normal e outra de slow mode;
  - Nsight Graphics GPU Trace (como administrador) com **vazão de leitura e escrita PCIe**, SM ativo, ocupação por engine (3D, COPY) e WFI, em normal e em slow mode.

**Passo 2: A/B com switches existentes, um fator por vez, 3 pares alternados por braço.**

| Braço | Switch (todos existem no HEAD) | Pergunta |
|---|---|---|
| A | `VICTORY_LEVELS_ON_DEMAND=1` (`tiles.rs:85`) | Quanta VRAM sai? Há níveis atrasados? |
| B | `VICTORY_RESIDENCY_HIGH=1` (`host.rs:503`) | O slow mode muda? |
| C | A + `VICTORY_CARD_BUFFERS_MB` e `VICTORY_CARD_WINDOWS_MB` subidos pelo que A liberou (`shadow.rs:357`, `:635`) | O G normal cai? |
| D | `VICTORY_UPLOAD_AHEAD=0` (fila COPY de texturas desligada; padrão do código é desligado; `victory play` liga em `apps/victory/src/play.rs`, `SETTINGS`; **só diagnóstico**, pode mudar o tempo de chegada de texturas) | O slow mode depende do copy engine? |

**Critérios de decisão, fixados antes de medir:**

| Resultado | Decisão |
|---|---|
| **H-BUS confirmada**: leitura PCIe da GPU ≥ 1,5 GB/s em média nos passes do título (≥ 20% do link x8) **ou** o braço C reduz G em ≥ 3 ms **ou** os braços A/B/D reduzem duração ou intensidade do slow mode em ≥ 30% | **Implementar V1** (prompt no doc 10) |
| **H-BUS refutada**, G ≥ C + 3 ms | Primeira intervenção de código = **H1** (helpers e clamps: dependências artificiais na cadeia da GPU) |
| **G < C − 3 ms** na nova baseline (por exemplo, se a baseline histórica era anterior a `GPU_RO_SKIP` e a GPU agora sobra) | Primeira intervenção de código = **C1** (resumo por lista), seguida de C2 |
| Medições instáveis (dispersão entre pares > ganho) | Não decidir; repetir com a RAM validada e menos instrumentação |

## Por que este ataque vem antes dos demais

| Critério | M0-R → V1 |
|---|---|
| Impacto líquido esperado | G −3 a −7 ms normal; dirigindo +4 a +8 fps (slow mode −50%). No modo normal o FPS só sobe com o lado C também, mas **no slow mode a GPU limita sozinha**, e ali o ganho é direto |
| Gargalo atual | Ataca a GPU, o lado que limita no pior modo e que empata no modo normal |
| Evidência | A mais forte do material inteiro, **local e na mesma classe de placa**: 3 → 21–25 fps só por colocação (`shadow.rs:284-292`, `:651-656`). Defeito de política demonstrado no código: o modo automático exclui a 4070 (`tiles.rs:79-92`) |
| Complexidade | Diagnóstico: baixa. V1: média, com mudanças concentradas em `shadow.rs` (limites), `tiles.rs` (política), `host.rs` (residência e orçamento) e `resource.rs` (classe das texturas) |
| Risco de corrupção | **O menor entre os candidatos de alto impacto.** Colocação não muda bytes. O risco fica em levels on demand, que tem teste no card |
| Risco de regressão | Thrash do VidMM e níveis atrasados. Mitigados por reserva, histerese e A/B de imagem |
| Validação | Objetiva: contadores DXGI, G por timestamp, vazão PCIe, comparação de imagem em steady state |
| Reversão | Por switch, sem migração de estado |
| Dependências | Nenhuma de código. Só V0 (recomendado) |
| Desbloqueio | Toda medição posterior de GPU (H1, S2, cadeia de mesh) fica contaminada enquanto o barramento disputa. U1 precisa da folga de VRAM para decidir GPU_UPLOAD. Todo ganho de CPU (C0–C3) vale 0 fps até G cair |

## Por que as outras candidatas não foram escolhidas primeiro

- **C2 (refresh por evento):** é o maior ganho de CPU, mas todo ganho só de CPU dá **0 fps** com G = 48 > C = 45. O risco de dados obsoletos é alto, e ele depende de C1 e da divisão de custo dos refreshes, que ainda não foi medida (se o custo for cópia real, C2 cai para 1–3 ms).
- **C1:** é habilitador; isolado dá 0 fps.
- **U1:** ganho menor, sobreposto com V0, e a decisão de colocação (GPU_UPLOAD) depende da folga de VRAM que V1 cria.
- **H1:** ganho provável de 1–2 ms, com pouca evidência de que o dreno seja nosso. É o plano B se H-BUS cair.
- **C0:** fácil e barato, mas não muda FPS sozinho. Entra em paralelo na onda 1 sem disputar arquivos. Escolhê-lo primeiro seria escolher a tarefa mais fácil.
- **C3:** maior risco de deadlock de todo o plano e depende de C1/C2. Escolhê-lo seria escolher a maior reescrita.
- **S1:** obrigatório, mas é **débito** (aumenta G). Entra na onda 1 para que as medições seguintes reflitam a carga verdadeira.
- **V0:** não é software. É pré-condição do passo 0 e não substitui V1: com x16 a leitura remota fica 2× mais barata, mas continua ~30× mais lenta que a VRAM.

## Quanto espero ganhar

| | Normal (a pé) | Dirigindo (slow mode) |
|---|---|---|
| Pessimista | 0 ms, 0 fps (H-BUS refutada: o plano passa para H1 sem perda de código) | 0 |
| **Provável** | G −3 a −7 ms; frame −2 a −3 ms enquanto C limita, ou seja, **+1 fps isolado**, e destrava os ganhos de C | **+4 a +8 fps** (8–11 → 13–17) |
| Otimista | G −10 a −14 ms | Slow mode eliminado (≈ fps normal) |

## Próximo gargalo

Com V1 bem-sucedido, **o thread de submissão (C ≈ 45 ms) passa a limitar o modo normal**. Por isso a onda 1 leva C0 e C1 em paralelo e a onda 2 leva C2. Depois das ondas de CPU, o gargalo volta para a GPU, no lado da execução e espera do título (doc 06 §5).
