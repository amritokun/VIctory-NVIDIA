# 07 — Ranking consolidado (dez melhores)

O ranking ordena por **retorno de engenharia sustentado por evidência**: ganho provável no caminho crítico × confiança ÷ (complexidade × risco). Pesa também o desbloqueio de etapas posteriores. "Ordem" é a ordem recomendada de execução, que difere do ranking por causa das dependências. V0 (link x16) e M0 (baseline) são pré-condições fora do ranking, mas a primeira ação é delas.

| Rank | ID | Nome | Subsistema | Evidência | Ganho provável | FPS esperado* | Confiança | Complexidade | Risco | Dependências | Ordem |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | **V1** | Árbitro de VRAM por calor + levels on demand por pressão + prioridade de residência | Colocação/residência | **L** forte na mesma classe (4070 SUPER: 3 → 21–25 fps); C (auto ≤ 8 GiB exclui a 4070) | G −3 a −7 (normal); slow mode −50% | +1 a +2 normal (com o lado C); **+4 a +8 dirigindo** | Baixa–média | Média | Médio (níveis atrasados, thrash) | M0; V0 recomendado | **1** (onda 1) |
| 2 | **C2** | Refresh por evento: conjunto sujo × conjunto usado, rota decidida por shadow | Coerência CPU | L (85–89% sem cópia, 14–19 ms); C (fallback em bloco) | C −5 a −8 | +1 a +2 (só com G caindo) | Baixa–média | Alta | Alto (dados obsoletos) | C1, M0 (split de custo) | 5 (onda 2) |
| 3 | **C1** | Resumo imutável por lista no Close | Planejamento da submissão | C (5–6 walks por submissão) | C −2 a −4 | +0,5 a +1 (combinado) | Média–baixa | Média | Médio | — | 2 (onda 1) |
| 4 | **U1** | Diff fundido no send, bytes mínimos, GPU_UPLOAD por classe | Upload | L (26–28 MB, 4,8–5,5 ms; SEND_BAR medido) | G −1 a −2, C −1 a −2 | +0,5 a +1 | Média–baixa | Média | Médio–alto (bordas, lifetime) | V1 (colocação), M0 | 6 (onda 2) |
| 5 | **H1** | Clamps de produtores já submetidos numa fase única; pular patch de EI idêntico; helpers por primeiro consumidor | Helpers GPU | L (~74 trocas/frame do clamp; 548 → 96 já obtido) | G −1 a −2 | +0,3 a +0,8 | Média–baixa | Média | Médio (argumentos obsoletos) | M0 | 7 (onda 2) |
| 6 | **C0** | LTO + codegen-units=1, depois PGO da ponte | Build | C (sem LTO) | C −1,5 a −3 | +0,3 a +1 (combinado) | Média | Baixa | Baixo–médio (UB latente) | — | 3 (onda 1) |
| 7 | **C3** | Segundo estágio de submissão | Publicação | C + I (auditoria §4.3.6) | C −3 a −5 | +0,5 a +1,5 (combinado) | Baixa | Alta | **Alto** (deadlock) | C1, C2 | 9 (onda 3) |
| 8 | **S1** | Corrigir os programas wave64 recusados | Tradutor | L (4 na 4070; 22–24 em outras rigs) | G **+0,1 a +1,5** (débito) | −0,2 | Média | Média–alta | Baixo para o runtime | — | 4 (onda 1) |
| 9 | **S2** | Wave64: metade local provada, trocas agrupadas | Tradutor | L (teto 1–3 ms; 212 barreiras necessárias) | G −0,5 a −1,5 | +0,1 a +0,4 | Baixa | Alta | Alto (equivalência) | S1, M0 (tempo ativo por PSO) | 8 (onda 2) |
| 10 | **T1** | Fila de texturas em array denso | Gravação de listas | L (5090 D: 226–277 ms/5 s) | 0 a −1,5 no frame | 0 a +0,5 | Baixa (Series S) | Baixa | Baixo | — | 10 (onda 3) |

\* "FPS esperado" é a contribuição **dentro da combinação provável** do doc 06, não isolada. Isoladamente, a maioria vale ~0 (doc 05 §4).

**Propostas minhas, ausentes nos quatro estudos:** V1 (na forma de árbitro por calor ligado a levels on demand e prioridade), V0 como pré-condição explícita, C0 (LTO; o A02 só citou PGO), a versão "por evento" de C2 (os estudos propunham memoizar a prova, e a memoização por época **já existe**) e a fase única de clamps de produtores de submissões anteriores (H1/X7).

**Fora do top 10, com motivo:**
- Dívida esparsa e lazy copy-back (A01.5): o relay já está fora do caminho crítico, e houve resultado nulo em outro lugar.
- Footprints do tradutor para CBV (A02.5/X1): ganho não medido; depende de C1.
- Memo de binding (A02.6): afeta threads de lista.
- Mesh/payload (A04.8): 86% em espera.
- AS/RT (A04.9): estado desconhecido no perfil.
- Occlusion real (A01.9): muda o que é desenhado, e o contrato do título não está provado.
