# Limitações e validação local

| Otimização | Evidência que o replay pode dar | Quando executar o título |
|---|---|---|
| Tradução RDNA2, cache de shader, PSO | Tempo frio/quente, imagem e recursos dos shaders e PSOs capturados. | Cobertura de variantes que ficam fora da amostra, corrida com criação dinâmica e tempo de boot completo. |
| Thin, descritores, refresh, detile, indirect, batch e submissão | Ganho de CPU/GPU da janela se o evento entra antes da etapa e percorre o mesmo caminho. | Contenção com threads de jogo, carga bindless diferente, interações e pacing reais. |
| Aliases, write watch, remaps e coerência | Correção e custo para transições e escritores representados, inclusive provas sintéticas específicas. | Escritas nativas concorrentes, caminhos inlined ou sem cobertura, pressão de longa duração. |
| Streaming | Custo e ordem para requisições e dependências executadas no scheduler real, quando suportadas. | Geração adaptativa de requisições, cache do título, pressão, latência interativa e stutter global. |
| Present, DLSS, FG | Teste visual da cadeia capturada se dados temporais e histórico estiverem completos. | Frame pacing percebido, HUD, input, display, latência e mudanças de cena. |
| Jogo e integração | Regressão gráfica observável na janela. | Boot/loader, HLE geral, lógica, input, áudio, estabilidade prolongada, FPS end-to-end. |

Replay host já pode isolar mudanças em GPU, barreiras e shaders substituídos. Para afirmar ganho de uma etapa do R16, exigir seus contadores e evidência de passagem pela implementação atual. Capturas com efeitos omitidos podem ser diagnósticos, com status explícito e fora do A/B.

## Critérios de validação

1. Gerar cenário sintético local com criação, escrita CPU, descriptor update, draw, fence e Present. Capturar, fechar processo e reproduzir com duas builds compatíveis. Confirmar bytes e pixels, incluindo reuso de ID/generation e rejeição de entradas incompletas. Usar aparelho de diagnóstico existente quando aplicável.
2. Gravar referência visual e hashes selecionados no runtime original. Validar replay da mesma build em processo novo, então duas execuções a partir do mesmo checkpoint. Verificar comandos, listas, fences, buffers consumidos, históricos e saídas. Comparar dois loops residentes com processo novo antes de habilitar loops como baseline.
3. Para cargas determinísticas comparar bytes exatos com padding excluído. Para imagens não determinísticas, fixar espaço de cor, dimensões, máscara justificada e tolerâncias antes do A/B. Registrar erro máximo, fração divergente e distância agregada. Para listas compactadas por atomics, comparar invariantes ou conjuntos de registros quando ordenação for livre. Usar diagnóstico de primeira divergência para separar dados faltantes de diferenças válidas.
4. Validar o próprio benchmark com A/A, depois uma mudança que afete comprovadamente uma etapa coberta. Variância A/A maior que o ganho torna o resultado inconclusivo. Medir custo incremental de instrumentação desligada, armada e durante a captura, RAM/VRAM máximas e pausa do corte. Comparar inicialização e janela contra as metas, com tamanho da cena e cache registrados.

Principais bloqueios realistas são checkpoint grande, GPUVA em blobs opacos, histórico temporal, corrida de escritores CPU/GPU, texturas sem restauração fiel e trabalho em filas auxiliares. Reportar o primeiro evento e capability faltante. Se a primeira cena falhar, escolher uma janela menor que preserve a carga-alvo ou implementar especificamente o requisito observado.
