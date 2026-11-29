# R9 — Veredito executivo

HEAD `6ce37af5d22b090f006e9b1a52ed343b9c6a5365`, branch `docs/rtx4070-findings`. Estudo estático: nada foi compilado, executado ou alterado. **Não há nova baseline no repositório**, então todas as previsões partem dos números históricos da RTX 4070 (Series S, DLSS performance, FG desligado, ~6.000 draws) e são **provisórias**. O relatório histórico não registra o commit medido (doc 01 §1).

Ponto de partida histórico (B0):

| Grandeza | Valor |
|---|---|
| Frame | ≈ 55 ms (18 fps) |
| CPU, thread de submissão | ≈ 45 ms |
| GPU ocupada | ≈ 48 ms |
| Bolha | ≈ 6 ms |
| Dirigindo (slow mode) | 8–11 fps |

## As 15 respostas

**1. Qual é o maior problema arquitetural do VIctory?**
Dois defeitos de direção:

- **(a)** A coerência é guiada pelo consumidor e verificada no único thread serial. O custo escala com draws × bindings (≈ 8 µs/draw no 5700X), não com bytes alterados, e 85–89% das verificações respondem "nada mudou".
- **(b)** A colocação em VRAM é decidida por frações fixas do orçamento, sem medir o que a GPU lê. Numa placa de 12 GB com link x8, isso deixa dados lidos a cada frame atravessando o PCIe.

(b) é o maior problema **de desempenho neste hardware**. (a) é o maior **teto estrutural de CPU** (doc 04 §1).

**2. O que aprendemos de realmente novo com os quatro estudos?**

- Que o VIctory **já tem** a maior parte do que os projetos externos fazem: memoização da prova por época, diff por bytes, relay assíncrono, reciclagem por fence, cache de PSO e memo de tabelas.
- Que o paralelismo da lane assíncrona é troca de executor, não de período.
- Que a falha da V2 tem um padrão nomeável: classificação **sobre** o legado, não no lugar dele.
- Três técnicas transferíveis com mérito: trim de residência com benefício mínimo e histerese (ReLink), plano por lista construído durante a gravação (Liberty/TotK) e patch de ExecuteIndirect só quando a assinatura difere (VKD3D-Proton).

O que **nenhum** estudo trouxe é o mais importante: a evidência local, na mesma classe de placa, de que **a colocação muda o tempo de GPU em 100–200× por passe** (`shadow.rs:284-292`, `:651-656`). Também ficou de fora que o modo automático de levels on demand **exclui a 4070** (`tiles.rs:79-92`).

**3. Qual projeto externo trouxe as melhores contribuições?**
**Project ReLink** (via R8-A01), pelo trim de residência (`mirrors_trim`/`mirror_trim.h`): é o único algoritmo externo que entra no primeiro ataque. Em segundo lugar, **VKD3D-Proton** (via R8-A04), pelo patch condicional de EI e pelo batching por primeiro consumidor (H1). Em terceiro, o **Liberty Android**, pelo resumo por lista (C1).

**4. Quais soluções atuais precisam ser substituídas?**

- Os limites estáticos `default_card_limits_mb`/`default_window_card_mb` → árbitro de VRAM por calor (V1).
- O limiar ≤ 8 GiB de levels on demand → decisão por pressão.
- O caminho de refresh "pedido → prova" para shadows de rota conhecida → invalidação por evento (C2).
- Os 5–6 walks por submissão → resumo por lista (C1).
- A passagem dupla de CPU sobre bytes sujos (refresh + send own) → diff fundido (U1).
- O perfil release sem LTO (C0).

**5. Quais técnicas já implementadas devem ser preservadas?**

- Prova lock-free por época (`WRITTEN_EPOCHS`).
- Thin (8 threads).
- Relay e flights.
- Cópias no card com compare por peça.
- Send own (o snapshot por submissão é necessário para a correção).
- `GPU_RO_SKIP`.
- Fila DIRECT única para o título.
- Mapeamento conservador de barreiras do título.
- Fallback genérico exato do wave64.
- Cache de pipelines e o warm.
- A regra de fence só depois do envio.

**6. Quais são as cinco maiores oportunidades de desempenho?**

1. **V1**: VRAM por calor + levels on demand + prioridade (G −3 a −7 ms normal; slow mode −50%).
2. **C2**: refresh por evento (C −5 a −8 ms).
3. **C3**: segundo estágio (C −3 a −5 ms).
4. **C1 + C0**: resumo por lista + LTO (C −3,5 a −7 ms).
5. **U1 + H1**: upload e helpers (G −2 a −4 ms).

Fora do software, o **link x16** (V0: G −2 a −4 ms; ganha mais se H-BUS for verdadeira).

**7. Previsão pessimista de FPS:** **18–19 fps** (0 a +1). Inclui ganho zero.

**8. Previsão provável de FPS:** **≈ 24 fps (22–26)**, com a GPU ainda limitando (G ≈ 39,5 ms, C ≈ 31 ms). Com link x16, ≈ 25. Dirigindo, 13–17 fps.

**9. Previsão otimista de FPS:** **≈ 31 fps (29–32)**. Exige H-BUS grande (V1 ≥ 10 ms), V0 eficaz, C2 com cobertura ≥ 70% e C3 sem regressão, **tudo ao mesmo tempo**.

**10. Qual intervenção você implementaria primeiro?**
O experimento **M0-R**: discriminação de barramento e residência, com switches que já existem e Nsight GPU Trace. Ele vem depois de conferir o link (V0). Se H-BUS se confirmar, a primeira intervenção de código é **V1, o árbitro de VRAM por calor** (prompt completo no doc 10). Se for refutada, é H1. Se a GPU sobrar na nova baseline, é C1.

**11. Por que escolheu essa intervenção?**

- Ataca o lado que limita no pior modo e empata no normal.
- Tem a evidência mais forte do material, local e na mesma classe de placa (3 → 21–25 fps só por colocação).
- Não altera bytes nem semântica, então é o menor risco de corrupção entre os candidatos de alto impacto.
- É reversível por switch e validável por contadores objetivos.
- Desbloqueia todo o resto: medições de GPU contaminadas por contenção de barramento enganam, e ganhos de CPU valem 0 fps até G cair.
- O experimento antes do código custa 1–2 dias e evita gastar uma onda numa hipótese falsa (doc 08).

**12. Quanto espera ganhar com ela?**
Provável: G −3 a −7 ms em cena a pé, o que dá **≈ +1 fps isolado** (a CPU passa a limitar), e **+4 a +8 fps dirigindo**. Pessimista: 0. Otimista: G −10 a −14 ms e slow mode eliminado.

**13. Qual será o próximo gargalo?**
O thread de submissão (C ≈ 45 ms) no modo normal, por isso C0 e C1 correm em paralelo na onda 1 e C2 vem na onda 2. Depois das ondas de CPU (onda 3), o gargalo volta para a **GPU, na execução e espera do título** (G ≈ 36–42 ms).

**14. É tecnicamente plausível atingir 30 FPS neste hardware?**
**Plausível, não provável.** As condições simultâneas são:

- G ≤ 30 ms (−18);
- C ≤ 29 ms (−16);
- bolhas ≤ 4 ms;
- slow mode ≤ +3 ms;
- débito de correção do wave64 pago.

Só o cenário otimista cumpre todas. O cenário provável para em ~24 fps. O fator decisivo é quanto do tempo "do título" é leitura pelo barramento (artificial) e quanto é execução: o relatório tratou os ~41 ms como teto fixo, e a evidência local diz que não é. Há tetos físicos: o link x8 limita todo o tráfego a ~165 MB/frame a 30 fps, e a CPU precisa chegar a ≤ 5,5 µs/draw, menos do que um Zen 5 X3D gasta hoje.

**15. Qual evidência poderia invalidar sua conclusão?**

- **Contra V1/H-BUS:** Nsight mostrando leitura PCIe da GPU < ~1 GB/s nos passes do título no modo normal e sem aumento no slow mode; **ou** slow mode persistindo com link x16, `VICTORY_UPLOAD_AHEAD=0` e fila COPY ociosa. Nesse caso, V1 vira telemetria e o plano B (H1) assume. O cenário provável cai para ~22 fps.
- **Contra C2:** a divisão de custo dos refreshes (`PREPARING`/`AMONG`/`FLUSHES`, `host.rs:12661-12760`) mostrando que a maior parte é cópia real, não verificação. Nesse caso, C2 vale 1–3 ms.
- **Contra a baseline:** uma nova baseline no HEAD com C muito abaixo de 45 ms (se a histórica for anterior a `GPU_RO_SKIP`). O plano continua válido, mas a ordem passa a favorecer ainda mais a GPU.
- **Contra 30 fps em qualquer cenário:** execução **ativa** do título (SM ativo, não espera) ≥ 30 ms na 4070 depois de V1. Nesse caso, nenhuma combinação de ponte chega a 33,3 ms sem mudar a tradução de shaders do título.

## Leitura recomendada

[01 Estado](01-ESTADO-ATUAL.md) · [02 Auditoria](02-AUDITORIA-DOS-QUATRO-ESTUDOS.md) · [03 Matriz](03-MATRIZ-DE-DESCOBERTAS.md) · [04 Arquitetura](04-ARQUITETURA-ALVO.md) · [05 Ganhos](05-PREVISAO-DE-GANHOS.md) · [06 Orçamento](06-ORCAMENTO-30FPS.md) · [07 Ranking](07-RANKING-DE-INTERVENCOES.md) · [08 Primeiro ataque](08-PRIMEIRO-ATAQUE.md) · [09 Ondas](09-ROADMAP-POR-ONDAS.md) · [10 Prompt](10-PROMPT-PRIMEIRA-IMPLEMENTACAO.md) · [11 Riscos](11-RISCOS-E-VALIDACAO.md) · [12 Rejeitadas](12-PROPOSTAS-REJEITADAS.md) · [Relatório final](RELATORIO-FINAL-R9.md)
