# Relatório final ASTRA

**Escopo:** VIctory-NVIDIA, branch `docs/rtx4070-findings`, HEAD `6603bd00` (a árvore tem um diff de diagnóstico sem efeito funcional). Rig de referência: Ryzen 7 5700X, RTX 4070 12 GB, 32 GB, Windows 11. Meta: 30 fps reais sem FG.

**Método:** leitura integral dos estudos R8, R8-A04, Liberty, R9, R10, R11, R12, R16 e `docs/research`, dos controles (`findings-rtx4070.md`, `findings.md`, `replay.md`, `bug-journal.md`) e do código citado. Nada foi compilado, executado ou alterado.

---

## As 14 perguntas

### 1. Qual é o maior gargalo atual?
Depende da cena, e esse é o primeiro achado que os estudos anteriores perderam:
- **Cena pesada (B1, 75 ms, 8.263 operações):** com maior probabilidade, a **cadeia serial do thread de submissão** (`Host::submit`: provar que nada mudou, esperar flights, cópias no card). A DIRECT fica ociosa ~12 ms/frame, ou seja, a GPU passa fome.
- **Cena de referência a pé (B0, 55 ms):** a **GPU**, por pouco (G 48 × C 45).
- **Dirigindo:** o **slow mode** da GPU, de longe.

O G0 (uma sessão de rig, sem código) confirma ou desmonta isso com o replay (G puro) e a linha do submit.

### 2. Qual é o maior problema de estabilidade?
O **slow mode dirigindo**: todo passe da GPU 1,7–2× mais lento, 8–11 fps, entrando e saindo como estado. É o maior custo isolado do emulador e acontece no uso típico. A causa mais provável e mais barata de testar é a **fila COPY de texturas** que o launcher liga (`VICTORY_UPLOAD_AHEAD=1`), com até 96 MiB em voo competindo com a DIRECT pelo link x8. O mesmo mecanismo já foi provado com a COPY de uploads (todo passe 2×). Logo atrás vêm a pressão de memória (commit ~45 GB num PC de 32 GB, VRAM a 98%) e as pipelines não prontas na primeira demanda (objetos faltando).

### 3. Qual é a intervenção com maior potencial de FPS?
Por regime:
- **Dirigindo:** eliminar o slow mode (A01/A02): de 8–11 para 13–16 fps. É o maior ganho concentrado do roadmap.
- **Regime normal:** a **coerência por evento** (A06: resumo por lista → refresh por evento), −5 a −10 ms de CPU. É o maior potencial estrutural, mas também de alto risco, e só vale com a cobertura provada (a lição da V2). Por isso entra depois de A04/A05, que revelam essa cobertura.

### 4. Resolver pipelines primeiro é a decisão correta?
**Não como primeira frente de FPS; sim como frente precoce de estabilidade, condicionada a uma contagem barata.**
- Contra: na cena de 75 ms, `making == 0` (nada compilando), e o slow mode é da GPU: compilação na CPU não deixa os passes da GPU mais lentos.
- A favor: uma PSO gráfica não pronta faz o draw ser **descartado** (objetos faltando), um compute pode esperar segundos, e 10 workers mais o driver disputam 8 núcleos durante o streaming.

O Z0 (contar eventos de PSO em gameplay com os logs existentes) entra no G0. Se mostrar ≥ 1 evento/min dirigindo com cache aquecido, a frente sobe para o PR-01 ou o PR-04. A sequência até "zero compilação desnecessária" (Z0–Z7) está no doc 06 §3.

### 5. Quanto processamento desnecessário ainda existe?
Com a evidência atual:
- **CPU:** o thread de submissão é ~100% trabalho da ponte (45–75 ms/frame). Dele, os refreshes custam historicamente 14–19 ms, e 85–89% das verificações respondem "nada mudou" (≈ 12–17 ms de prova sem efeito). Write watch ~4,6 ms, merge sob writes 2,7–4,9 ms e cópias no card 6,4–7,8 ms são parcialmente necessários. **Eliminável com engenharia defensável: ~10–20 ms de CPU serial.**
- **GPU:** helpers de 8,6–9,8 ms e uploads de 26–28 MB/frame (4,8–5,5 ms) são artificiais. **Eliminável: ~3–6 ms**, a confirmar pelos tetos do replay.
- **Memória:** cópias duplicadas de buffers, staging retido e níveis de textura sem dados. Ao abrir o jogo, ~24 GB de commit para um título de ~13,5 GB.
- **Ausente (não é ganho):** passes omitidos (`LEAVE_OUT`), recusas wave64 e o construtor de RT desligado. São trabalho que **falta**, não que sobra.

### 6. Quais são as dez melhores intervenções?
Em ordem de execução, não de ranking puro:
1. **A01/A02** slow mode (contenção da COPY de texturas ou residência sob pressão);
2. **A04** esperas artificiais de dependência no submit;
3. **A05** prova de limpeza local (P04 prova por gap, P01);
4. **A07** perfil de build (ThinLTO → LTO + CGU=1);
5. **A08** prontidão de pipelines (marcas honestas, prefetch por primeira demanda);
6. **A03** causa raiz do flicker de folhagem (destrava ~0,8–3 GB de VRAM);
7. **A06** coerência por evento (C1 → C2);
8. **A12** helpers GPU (clamps, patch de EI idêntico);
9. **A14** reinvestir VRAM liberada (com o teto do replay);
10. **A13** upload com bytes mínimos.

Fora do top 10, mas obrigatórias: **A16** (correção das recusas wave64: débito) e **A11** (invalidação seletiva do cache).

### 7. Quais são as cinco primeiras PRs e por que nessa ordem?
- **PR-01:** slow mode (A01, ou A02 se o G0 negar a contenção). O maior custo isolado, testável ao vivo em minutos, sem risco para os bytes. Estabilizar o regime antes de medir CPU.
- **PR-02:** o maior bloco serial medido no submit (A04 se as esperas passarem de 5 ms, senão A05). É o gargalo provável da cena pesada.
- **PR-03:** LTO (A07), em paralelo. Multiplica todo ganho de CPU e não conflita com nada.
- **G1:** reavaliação.
- **PR-04:** pipelines (A08), se houver eventos em gameplay; senão, o flicker (A03).
- **PR-05:** o segundo bloco serial + C1 em sombra, a fundação de A06 com prova de equivalência.

### 8. Quais propostas não valem o risco?
- V2 por página como projetada.
- Zero-copy universal.
- COPY dedicada para uploads.
- Estreitar barreiras do título e filas do título em paralelo.
- GPU_UPLOAD global.
- Lazy copy-back.
- Offloading para a GPU em geral (R12).
- Replay D3D12.X completo agora (R16).
- Submissão em dois estágios (A15) antes de A06.
- Otimizar wave64/mesh antes de corrigir as recusas.
- Occlusion culling e aproximações de shader.
- **Ligar o árbitro de VRAM sem `LEVELS_ON_DEMAND=0`**: religa um defeito visual conhecido.

### 9. Qual é o caminho mais curto para 20 fps estáveis?
Na cena de referência a pé, que hoje está em ~18 fps e é limitada pela GPU:
1. PR-01 (acabar com o slow mode: sem isso não há "estável" dirigindo);
2. PR-02 + PR-03 (encolher C, o que reduz a bolha);
3. A12/A14 pelo teto do replay (G −2 a −5 ms).

Isso dá ~20–21 fps a pé no intermediário. Dirigindo, 20 fps exige também a cena a pé perto de 42 ms (só no otimista). Na cena pesada, 20 fps exige G puro ≤ ~45 ms no replay: **depende do G0**.

### 10. Qual é o caminho tecnicamente defensável para 30 fps?
Só na cena de referência e com duas condições que nenhuma evidência garante hoje:
- **C ≤ 31 ms:** A04 + A05 + A06 com cobertura ≥ 70% + A07 + A15.
- **G ≤ 30 ms:** A12 + A13 + A14 no otimista **e mais ~6 ms** cortados do trabalho ou da espera do próprio título na GPU (cadeia produtor → mesh, A17 depois de A16).

Além disso: slow mode eliminado e a bolha ≤ 3 ms. O roadmap chega no máximo a ~25 fps no otimista. **30 fps não tem sustentação técnica com a evidência atual.** Na cena pesada de 8.263 operações, 30 fps está bloqueado estruturalmente (pergunta 12).

### 11. Quais gargalos provavelmente surgirão depois dos atuais?
1. Com o submit menor, **a GPU** passa a limitar a cena pesada (execução e esperas do título; dreno antes dos passes de mesh).
2. Com o slow mode resolvido, **o barramento x8** sob streaming (uploads + leitura remota + texturas).
3. Com a COPY contida, **a VRAM**: o espaço livre está preso pelo flicker (A03).
4. Com as pipelines prontas, **a compilação do driver** em conteúdo nunca visto e o **lock da fila de texturas** (A18).
5. No fim, **o thread de submissão único** como teto de escala (A15).

### 12. Existe alguma limitação estrutural que impeça os objetivos neste hardware?
Sim, três:
- **Submissão serial por construção** ("one submission at a time from preparation to copy-back"). A 8.263 operações, 30 fps exige ≤ ~3,8 µs por operação. O 5700X gasta ~7,5–8,3 µs hoje, e o Zen 5 X3D, ~5,6. Sem mudar a escala (A06 + A15), a cena pesada não chega a 30 fps em nenhuma CPU atual.
- **PCIe Gen3 x8** (se confirmado): ~5 GB/s efetivos, ~165 MB/frame de **todo** o tráfego a 30 fps. Isso limita o streaming dirigindo. Rechecar a largura do link antes de culpar o software.
- **12 GB de VRAM** para um título de ~13,5 GB de memória com cópias da ponte: a colocação por calor é obrigatória, e a folga depende de A03.

Para **20 fps a pé**, nenhuma é impeditiva. Para **30 fps**, as três juntas, mais um G do título que não se sabe reduzir, impedem com a evidência atual.

### 13. O que estamos fazendo de desnecessário que um jogo nativo de PC não precisaria fazer?
- Manter duas cópias de cada buffer (RAM do título e VRAM) e provar a cada submissão, faixa por faixa, que a cópia da RAM não mudou: 9–11 mil verificações/frame, ~89% inúteis.
- Consultar o write watch do kernel e mesclar bytes do título sob escritas da GPU em voo.
- Devolver para a RAM o que a GPU escreveu (compare, hash, relay), caso a CPU leia.
- Esperar flights por dependências que são só declaradas (a família do `GPU_RO_SKIP`).
- Clamp dos argumentos de ExecuteIndirect com trocas graphics↔compute.
- Emular wave64 em warps de 32.
- Traduzir shaders e criar PSOs durante o jogo.
- Subir texturas por uma fila COPY concorrente durante o streaming.
- Reter staging e janelas que um jogo nativo nunca alocaria.

Um jogo nativo escreve direto em recursos que já sabe onde estão. Quase todo o custo do VIctory vem da **memória unificada do console emulada sobre uma placa discreta**.

### 14. Quais propostas dos estudos anteriores estão erradas, superestimadas ou desatualizadas?
- **R9, V1 como 1ª alavanca de GPU:** superestimada. A evidência "3 → 21–25 fps" já está colhida nos defaults atuais. Levels on demand (2,2–3,0 GB) está bloqueado por flicker, o que o R9 desconhecia. O "G −3 a −7 ms" não tem base no HEAD.
- **R9, baseline de 55 ms e C = 45:** desatualizada. B1 é 75 ms, e C provavelmente mudou com o `GPU_RO_SKIP`.
- **R9, M0-R via Nsight:** a discriminação de colocação sai mais barata do replay (`--buffers vram`), e a de contenção, de `VICTORY_AB`.
- **R9, prompt E4:** a prioridade de residência por classe não foi entregue.
- **Relatório 4070, "teto do título ~24 fps":** superestima a parte intrínseca (41 ms com WFI de 45–50%).
- **Relatório 4070, "o anel sobe blocos inteiros de 64 KiB":** contradito pelo `send::take`.
- **R10, ranking por simplicidade:** P01 tem economia certa e provavelmente invisível. O ranking não mede impacto.
- **R11, rank 1 (coalescer miss L1):** provavelmente raro (`Shader` memoiza). O R11 não liga pipelines à cena medida (`making == 0`).
- **R12, Fill de CBV como offloading:** é a família de esperas de dependência, e o estágio já está ligado (`CARD_STEPS=2`).
- **R16, "precede o roadmap":** superado pela decisão do usuário e pela cobertura do replay host.
- **R8-A04, prioridade de wave64 e mesh:** superestimada (212 barreiras necessárias, 86% do mesh em espera).
- **R8-A01, hash na captura:** inaplicável ao VIctory.
- **R0–R7, "R0: meça tudo primeiro":** correto na intenção, mas genérico. O G0 aqui mede quatro coisas com uma decisão escrita para cada uma.
