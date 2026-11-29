# 05 — Previsão quantitativa de ganhos (provisória)

**Não há nova baseline no repositório.** Todos os números partem da baseline histórica da 4070 e são provisórios. Cada linha admite ganho zero. Os ganhos de linhas diferentes **não se somam**: as sobreposições e a combinação estão no doc 06.

## 1. Baseline histórica de referência (B0)

Heavy scene a pé, Series S, DLSS performance, FG desligado, ~6.000 draws/frame (relatório §§1–5):

| Grandeza | Valor | Faixa |
|---|---:|---|
| Frame | **55 ms (18,2 fps)** | 53–58 ms (17–19 fps) |
| CPU, thread de submissão (C) | **45 ms** | 39–50 |
| GPU ocupada (G) | **48 ms** | ~48, 85–89% |
| Bolha não sobreposta (B): GPU ociosa esperando submissão | **6 ms** | 5–7 |
| Slow mode (dirigindo) | 90–125 ms (8–11 fps) | — |

Modelo do período (doc 06): **T ≈ max(C, G) + B**. B encolhe quando um lado tem folga: ≈ 6 ms com |C−G| < 3 ms, ≈ 4 ms com folga de 3–8 ms e ≈ 2,5 ms com folga > 8 ms. Esses valores de B são **heurísticos**, derivados do único ponto medido (C ≈ G → B ≈ 5–7). O ponto RTX 5080 (GPU ociosa 8–9 ms atrás da CPU, `findings.md`) sugere que B não some quando a CPU limita.

## 2. Tabela principal

ΔC e ΔG são reduções internas do subsistema (ms/frame, provável). "ΔT isolado" é a redução de frame **aplicando só aquela intervenção** a B0, pelo modelo acima. É aí que aparece que reduções de um lado só valem com o outro.

| ID | Intervenção | Custo atual do subsistema | Eliminável | Custo adicionado | Pessimista | **Provável** | Otimista | ΔC prov. | ΔG prov. | ΔT isolado | FPS isolado | Confiança |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| V0 | Link PCIe x16 (hardware) | Upload 4,8–5,5 ms + leitura remota desconhecida | Metade do tempo limitado por barramento | 0 | 0 | **2–4 ms G** | 6–8 G | 0 | 2–4 | 0–3 | +0–1 | Média (upload), baixa (resto) |
| M0 | Baseline + discriminação H-BUS | — | — | Instrumentação ≤ 2% em run leve | 0 | **0** | 0 | 0 | 0 | 0 | 0 | — (habilitador) |
| V1 | Árbitro de VRAM por calor + levels on demand por pressão + prioridade de residência | Fração do título limitada por barramento: **não estimável**; slow mode +35–70 ms | Leitura remota do que couber na VRAM liberada (2,2–3,0 GB estimados de níveis sem dados) | CPU de UpdateTileMappings 0,2–1 ms; compare no card de cópias novas +0,2–1 ms G; −0,5–2 ms C de snapshots | 0 | **3–7 ms G** (normal); slow mode −50% | 10–14 G; slow mode eliminado | −1 a +1 | 3–7 | 0–3 (C limita) | +0–1 normal; **+4–8 dirigindo** | Baixa–média |
| U1 | Diff fundido no send + bytes mínimos + GPU_UPLOAD por classe | G: 4,8–5,5 upload; C: passagem do send own (parte de 6,4–7,8) | Padding e memória não vigiada copiada inteira; 1 passagem CPU | WC: 3 → 8–9 ms C se for GPU_UPLOAD em massa (medido) | 0 | **1–2 G, 1–2 C** | 3,5–4,5 G; −1 C | 1–2 | 1–2 | 1–2 | +0,3–0,6 | Média–baixa |
| H1 | Helpers: fase única de clamps de produtores já submetidos, pular patch de EI idêntico, compare/prefetch por primeiro consumidor | G helpers 8,6–9,8 (clamp e trocas ≥ 0,33–2,3 ms como limite inferior) | Dispatches e trocas de subcanal desnecessários | ~0 | 0 | **1–2 G** | 3 G | 0 | 1–2 | 0–1 | +0–0,3 | Média–baixa |
| C0 | LTO + codegen-units=1 (+ PGO depois) | Todo o C | 3–8% típico em Rust | Tempo de build; risco de expor UB latente | 0 | **1,5–3 C** | 4 C | 1,5–3 | 0 | 0 (G limita) | 0 | Média |
| C1 | Resumo imutável por lista no Close | Planejamento 6,7–7,8 + re-walks em lists' steps | 30–50% dos walks | +CPU nas threads de lista (paralelo) | 1 | **2–4 C** | 6 C | 2–4 | 0 | 0 | 0 | Média–baixa |
| C2 | Refresh por evento (conjunto sujo × conjunto usado) | Refreshes 14–19 ms (+ parte do write watch 4,6) | Verificações de faixas limpas dos shadows Evented | Índice de intervalos por página notada | 0 (abandono se cobertura < 70%) | **5–8 C** | 10–12 C | 5–8 | 0 | 0 | 0 | Baixa–média |
| C3 | Segundo estágio de submissão | Heap wait 0,5–1,1 + envio 1,3–2 + pós-envio 1,1–1,3 + gravação da lista própria | Sai do período serial | Lock/handoff; risco de regressão | 0 / regressão | **3–5 C** | 7–9 C | 3–5 | 0 | 0 | 0 | Baixa |
| T1 | Fila de texturas em array denso | 226–277 ms/5 s de espera de lock (5090 D, 4K) | Espera nas threads de lista | ~0 | 0 | **0–1,5 T** | 3 T | indireto | 0 | 0–1,5 | +0–0,5 | Baixa no perfil Series S |
| S1 | Corrigir os programas wave64 recusados | Trabalho hoje **descartado** | — | **+0,1–1,5 ms G** (trabalho devolvido) | −1,5 G | **−0,5 G** | 0 | 0 | −0,5 | −0,5 | −0,2 | Média (sinal), baixa (valor) |
| S2 | Wave64: provar metade local, juntar trocas | Categoria ~8,6 ms; teto histórico 1–3 ms | Trocas e barreiras provadamente locais | Variantes no cache | 0 | **0,5–1,5 G** | 3 G | 0 | 0,5–1,5 | 0–0,5 | +0–0,2 | Baixa |

## 3. Notas por intervenção

**V0.** Evidência: o próprio relatório (x8 inesperado; ~4,7 GB/s efetivos no upload). Hipóteses: que o slot primário do B450 negocie x16 com o 5700X, que a causa seja assentamento, sujeira ou slot errado, e que a configuração de BIOS não force bifurcação. Ganho zero se o slot for eletricamente x8. **Não é software, mas muda todas as outras medições, então vem antes da baseline.**

**V1.** Evidências: D01–D04, D06, D29. Hipóteses: (a) dados lidos a cada frame ainda estão fora da VRAM com os limites padrão (≈ 1,85 GB de cópias e ≈ 0,93 GB de janelas no orçamento de ~10,3 GB); (b) levels on demand libera de fato ≥ 1,5 GB na carga real; (c) o VidMM respeita a prioridade. Ganho zero se o M0 mostrar leitura PCIe da GPU desprezível nos passes do título. Regressão possível: pressão maior → thrash do VidMM, níveis atrasados (pop-in = redução involuntária de qualidade), custo de `UpdateTileMappings` em picos de streaming.

**U1.** Evidências: D13–D16. Hipótese: parte dos 26–28 MB é padding, memória não vigiada copiada inteira ou recursos frios. Ganho zero se forem todos runs reais alterados. O GPU_UPLOAD só ativa por classe quando a GPU limita, porque o HEAD mostra +5–6 ms de CPU no modo global.

**H1.** Evidências: D17–D19. O limite inferior das trocas (530 × 4,4 µs ≈ 2,3 ms) inclui as do título. Atribuo ao clamp ~74 trocas ≈ ≥ 0,33 ms, mais o dreno que cada troca força em passes de baixa ocupação, o que explica a faixa provável de 1–2 ms. Ganho zero se o dreno for intrínseco aos produtores do título.

**C0.** Evidência: D12 e prática geral de Rust. Hipótese: código quente com chamadas entre unidades de codegen. Ganho zero possível. O risco real é expor UB latente em um crate com ~2.460 blocos `unsafe`; mitigado pela suíte de 1.233 testes e pelo A/B de bytes.

**C1/C2.** Evidências: D09–D11, auditoria §4.3.5. Hipóteses: que o custo dos refreshes esteja na verificação de faixas limpas e nos re-walks, não na cópia dos ~11–15% que copiam. **Esta é a hipótese mais importante a confirmar no M0, com o split que o código já expõe** (`PREPARING[0]`, `AMONG[0..3]`, `FLUSHES[0..3]` em `host.rs:12661-12760`). Se a maior parte for cópia real, C2 cai para 1–3 ms.

**C3.** Evidência: auditoria §4.3.6, D25. Hipótese: as etapas depois de `send::take` não dependem do próximo `Batch`. O risco de deadlock é alto (PREPARED, CARD_WORK, lock `submitted`).

**S1.** É débito, não ganho. Sem ele, qualquer FPS medido está abaixo da carga do console.

## 4. Redução interna × redução do caminho crítico

- Cada intervenção de CPU isolada tem **ΔT = 0** em B0, porque G = 48 > C. Cada intervenção de GPU isolada tem ΔT ≤ 3 ms, porque C = 45 passa a limitar.
- **Logo, nenhuma intervenção sozinha passa de ~+1 fps no modo normal.** O caminho exige pares: V1+V0+U1+H1 no lado G **e** C0+C1+C2(+C3) no lado C.
- A exceção é o **slow mode**: ali a GPU limita sozinha (CPU esperando a GPU 33–50 ms), então V1/V0 têm efeito direto de frame dirigindo.
