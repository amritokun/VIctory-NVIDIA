# 06 — Orçamento de 33,33 ms e projeção por ondas

## 1. Modelo de dependências

```
título (threads) ──► gravação thin (8 thr) ──► [Host::submit: SERIAL, C] ──► fila DIRECT (G) ──► present
                                                     ▲                          │
                                                     └──── relay (fora do caminho, ~1–2 ms de espera)
```

- **Throughput:** T ≈ max(C, G) + B. C é o serviço do thread de submissão por frame, G é o tempo ocupado da fila DIRECT e B é a bolha não sobreposta (GPU sem trabalho pronto ou CPU esperando a GPU) mais o pacing.
- **B depende da folga:** com C ≈ G, as variações de cada lado viram bolha (histórico: 5–7 ms). Valores heurísticos: B ≈ 6 / 4 / 2,5 ms para folga < 3 / 3–8 / > 8 ms (doc 05).
- **Sobreposições que não podem ser somadas:**
  - V0 e V1 (o mesmo tempo limitado por barramento);
  - V0 e U1 (o mesmo upload);
  - C1 e C2 (os mesmos walks);
  - C2 e o write watch;
  - V1 e o CPU de snapshots (V1 tira trabalho de CPU ao pôr cópias no card).

  Nas somas abaixo, os itens sobrepostos entram com o menor dos dois mais 50% do outro.
- **Slow mode** é um estado separado: nele a GPU limita sozinha (CPU esperando 33–50 ms). Fica fora da média e é projetado à parte.

## 2. Condições simultâneas para 33,33 ms

| Condição | Valor | Redução a partir de B0 |
|---|---|---|
| G (fila DIRECT ocupada) | **≤ 30 ms** | **−18 ms** (−37%) |
| C (thread de submissão) | **≤ 29 ms** | **−16 ms** (−36%); de −10 a −21 conforme a faixa histórica 39–50 |
| B (bolhas + pacing) | **≤ 4 ms** | exige que um lado tenha ≥ 3 ms de folga |
| Slow mode | **≤ +3 ms** no frame | quase eliminado |
| Débito de correção S1 | pago | +0,1–1,5 ms G |
| FG, resolução, qualidade | inalterados | — |

As cinco condições precisam valer **ao mesmo tempo**, em cena pesada a pé **e** dirigindo.

## 3. Respostas quantitativas (seção 10 do prompt)

- **Quanto tirar da CPU crítica:** 16 ms (10–21). Em µs/draw: de ≈ 7,5–8,3 para ≤ 5,5 a 6.000 draws, menos do que o 9800X3D gasta hoje (5,6). **Ajuste fino não chega lá; é preciso eliminar trabalho (C2) e tirar trabalho do período serial (C1, C3).**
- **Quanto tirar da GPU crítica:** 18 ms.
- **Trabalho auxiliar eliminável:** na GPU, dos 8,6–9,8 ms de helpers, ≈ 3–5 ms (upload 2–3 via V0/U1, clamps/compare 1–2). Na CPU, o thread de submissão é **100% ponte**; eliminar 36% dele é a meta.
- **Quanto do "título" é execução real:** **não estimável** com as evidências atuais. Faixa plausível de 25–35 ms, por três indícios:
  - na 4070 SUPER, depois de pôr as cópias no card, os comandos do título somaram 27–44 ms (`shadow.rs:284-292`);
  - na RTX 5080 (~1,7× a 4070 em vazão), a GPU ficou ocupada ~19–24 ms em Series X, numa cena mais leve (`findings.md`);
  - o relatório registra WFI de 45–50%.

  Medição necessária: Nsight GPU Trace com vazão de leitura PCIe e SM ativo por faixa, em normal e em slow mode (M0).
- **Espera ou dependência artificial:**
  - B = 5–7 ms;
  - o dreno induzido pelos clamps (parte das ~74 trocas por frame);
  - o tempo dos passes do título que esperam leitura remota (H-BUS): não estimável hoje, com potencial de vários ms.
- **Custos que precisam permanecer:**
  - execução do título;
  - tradução de comandos (threads de lista);
  - detecção de escritas CPU no conjunto lido (write watch/guards);
  - transferência dos bytes realmente alterados (com meta ≤ 8 MB/frame, ~1–1,5 ms G em x8);
  - compare de escritas de shader nas faixas declaradas;
  - relay das faixas que a CPU lê;
  - DLSS SR.
- **Otimizações que só transferem o gargalo:**
  - qualquer corte só de CPU enquanto G > C (provado pelo relatório §3);
  - V1 sozinho enquanto C > G;
  - GPU_UPLOAD global (move ~5 ms da GPU para a CPU, `host/send.rs:190-205`);
  - fila COPY para uploads (move para contenção de link);
  - lane assíncrona (move o executor);
  - remover helpers sem prova (move o custo para corrupção).
- **Teto arquitetural neste hardware:**
  - **Barramento:** Gen3 x8 ≈ 7,9 GB/s nominais e ≈ 5 GB/s efetivos medidos. A 33 ms, isso dá ≈ 165 MB/frame de **todo** o tráfego (uploads, leitura remota, streaming, readback). Com x16, ≈ 330 MB. Se a carga de streaming dirigindo, somada a leituras remotas, passar de ~100 MB/frame, x8 é teto físico.
  - **CPU:** um thread serial a ≈ 8 µs/draw. O segundo estágio (C3) troca esse teto por max(estágio 1, estágio 2).
  - **VRAM:** 12 GB para os ~13,5 GB de memória do título mais as cópias da ponte. Nem tudo cabe, e a colocação por calor é obrigatória, não opcional.
- **Maior oportunidade ainda não explorada:** colocação em VRAM por calor, com levels on demand por pressão na classe 12 GB (V1), mais o link x16 (V0). Nenhum estudo propôs isso, e é a única que pode tirar ≥ 10 ms de G sem mexer em shader.

## 4. Cenários (frame normal, cena pesada a pé)

| | Pessimista | **Provável** | Otimista |
|---|---|---|---|
| Intervenções que sobrevivem | C0, U1 parcial, H1 parcial; V0 nulo; V1 nulo; C2 abandonado | V1 (provável), C0, C1, C2, U1, H1, S1, S2; C3 parcial | Todas no otimista, H-BUS grande, V0 eficaz |
| Frame inicial | 55 ms (18,2 fps) | 55 ms | 55 ms |
| Redução líquida de CPU | −2,5 ms → C 42,5 | −14 ms → **C 31** (28–35) | −19 ms → C 26 |
| Redução líquida de GPU (inclui débito S1) | −0,5 ms → G 47,5 | −8,5 ms → **G 39,5** (36–42) | −19,5 ms → G 28,5 |
| Bolha B | 6 | 2,5 | 4 |
| **Frame final** | **53,5 ms** | **42 ms** (38,5–45) | **32,5 ms** |
| **FPS previsto** | **18–19** (0 a +1) | **≈ 24** (22–26) | **≈ 31** (29–32) |
| Com V0 (x16), se não incluído | +0–1 fps | +1–2 fps (G −2) → ≈ 25 | já incluído |
| Dirigindo (slow mode) | 8–11 fps | 13–17 fps | ≈ normal |
| Gargalo remanescente | GPU e CPU empatados | **GPU** (execução e espera do título) | Os dois no limite; barramento x8 se V0 falhar |
| Principais riscos | Nenhum ganho visível, correção intacta | V1 sem efeito se H-BUS for falso; C2 sem cobertura | Superposição otimista de ganhos não independentes |
| Confiança | Média | **Baixa–média** | Baixa |

**Veredito do cenário provável: ≈ 24 fps (22–26), não 30.** O cenário provável não chega a 30 FPS, e não forcei que chegasse.

## 5. Evolução por onda (provável, com pessimista e otimista entre parênteses)

| Onda | Integra | C | G | B | Frame | FPS |
|---|---|---:|---:|---:|---:|---|
| Onda 0 | V0 + M0 (nova baseline) | 45 | 48 (46 com x16) | 6 | 55 (52–55) | **18** (18 / 19) |
| Onda 1 | V1, C0, C1, S1 | 40 | 43 | 4 | 47 | **21** (18,5 / 23) |
| Onda 2 | C2, U1, H1, S2 | 33 | 39,5 | 4 | 43,5 | **23** (19,5 / 27) |
| Onda 3 | C3, T1 | 30 | 39,5 | 2,5 | 42 | **24** (19,5 / 29–31) |
| Onda 4 (condicional) | Atribuição do título (cadeia produtor → mesh) depois do M0 | 30 | 33–36 (se a espera do título for artificial) | 2,5 | 36–38,5 | **26–28** (— / 31–32) |

Depois da onda 3, **o gargalo é a GPU no lado do título.** A onda 4 só existe se o M0 ou o pós-V1 mostrar que os passes de mesh "em espera" esperam trabalho nosso (clamps, helpers, leitura remota) e não produtores do título.

## 6. O que falta descobrir para afirmar 30 FPS

1. Vazão de leitura PCIe da GPU durante os passes do título, em normal e em slow mode (valida ou mata H-BUS, e portanto V1).
2. A divisão do custo dos refreshes: sift de faixas limpas, update sem cópia e cópia real (decide C2).
3. Se a baseline histórica é anterior a `GPU_RO_SKIP` (decide o C real hoje).
4. A largura real do link sob carga (V0).
5. A ocupação por fila (DIRECT, COPY de texturas) no início e no fim do slow mode.
6. A VRAM por classe e as cópias e janelas recusadas por falta de espaço (`CARD_REFUSED`, `shadow.rs:584`).
