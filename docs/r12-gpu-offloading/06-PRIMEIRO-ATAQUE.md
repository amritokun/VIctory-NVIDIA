# Primeira PR — Medir um Fill de CBV residente do início ao consumo

A primeira PR proposta é de atribuição, com ganho esperado de **0 ms** nela própria. O candidato funcional que ela valida é o estágio 1 de Card Steps. O precedente mais forte é uma dependência real de fill/copy que já fez o host esperar. A rota GPU está implementada e o risco da experiência fica delimitado ao Fill. Sob exposição, seu orçamento provável de economia líquida é 0,3–1,5 ms por frame. [Histórico e invariantes](../../crates/victory-gpu/src/host/card_steps.rs#L11) · [Previsão](04-PREVISAO-DE-GANHOS.md)

## Escopo concreto

- Em `Host::submit`, `Host::card_steps` e `take_steps`, relacionar a tentativa de Fill com identificador sintético de submissão, bytes, categoria de backing e motivo de recusa. Reusar contadores de `noted`, `count_refusal` e `log`. No legado, marcar a espera cujo range intersecta a fonte e o fence que libera o produtor. Distinguir custo de preparar a rota e custo de esperar no lock.
- Marcar prelude e primeiro consumo no escopo já suportado pela timeline, sem consulta síncrona à GPU. Contar slots, scratch em voo, bytes de copy e casos de fallback. Agregar por frame para limitar perturbação e evitar log por draw. Usar o caminho de verificação existente quando aplicável, com comparação dos CBVs por versão fora da coleta de performance.
- Piloto apenas para Fill de CBV com slot privado e backing DEFAULT único. Regiões opacas, compartilhadas por views mutáveis, DMA/I/O, writes concorrentes, alias ou múltiplos produtores vão ao legado quando a ordem e a versão não puderem ser provadas. A observação CPU e os pontos de publicação do título mantêm sua semântica.

[Submit](../../crates/victory-gpu/src/host.rs#L8650) · [Admissão](../../crates/victory-gpu/src/host/card_steps.rs#L1486) · [Verificação](../../crates/victory-gpu/src/host/card_steps.rs#L1193) · [Contadores](../../crates/victory-gpu/src/host/card_steps.rs#L1870)

## Validação que o usuário fará no rig

1. A/B pareado com `VICTORY_CARD_STEPS=0` e `=1` e a mesma configuração de relay exato nas duas variantes. Confirmar pela telemetria a tomada de fills e isolar a classe privada dos demais casos do estágio 1. Coletar rodadas leves para FPS real e traço separado para CPU, prelude, fence e consumidor. Estágio 2 é outro experimento.
2. Verificar valor de CBV para primeiro e último consumidor, bytes vizinhos, writes nativos anteriores e posteriores, remap/alias, produtor em voo e slot reciclado. Comparar frames equivalentes e side effects relevantes. Reprovar qualquer divergência, inclusive de visibilidade. Manter saídas derivadas fora do checkout.
3. Critério proposto para uma PR funcional posterior é economia mediana replicada acima de **0,3 ms** e da variabilidade A/A, P95/P99 estáveis, bytes e VRAM em voo contabilizados e nenhuma divergência detectada. Se o caminho existente já captura a classe, avaliar o gate atual. Se uma recusa dominar e a prova for simples, ampliar somente aquela condição. Se o tempo estiver oculto ou houver divergência, encerrar a classe e passar para a prova CPU de gaps.

O levantamento atual é estático. Nenhum teste, build ou execução do título integra esta entrega.
