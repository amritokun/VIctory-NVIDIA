# Comparativo H–I–J

| Área | Estado | Evidência |
|---|---|---|
| H.1/H.2 compilador | auditado | testes internos e B.1 |
| H.3 cache | implementado | `22f4546`, 8 testes |
| H.4/H.5 engine/memória | auditado | benchmarks e testes anteriores |
| I hardware | auditado | RTX 3060 confirmada, AVX2 detectado |
| J gráficos/apresentação | não concluído | requer profiling/gameplay |

Não há comparação de FPS reais entre H/I/J porque não houve gameplay manual.

## Atualização da continuidade

H.6/H.7/H.8 e I.1-I.4 foram auditadas novamente. O tradutor já contém DCE,
folding, propagação/reuso, simplificação de fatos, loads e detecção dinâmica de
wave; descritores, buffers, residency e budgets já possuem fallbacks e
instrumentação. Sem captura de gameplay com correlação de frametime, nenhuma
alteração agressiva foi promovida.

Foi validada uma melhoria de segurança do compilador DXC: o caminho opt-in
recusa DXIL sem `dxv.exe` válido e retorna ao D3DCompile. O harness VALU foi
isolado por formato, preservando toda a cobertura. Isso é estabilidade/validação,
não ganho de FPS.

J permanece parcialmente implementada pela integração existente de Streamline,
DLSS/FSR, frame generation e pacing. Optical flow experimental adicional não
foi implementado sem uma interface autorizada e validação visual.
