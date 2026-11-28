# Shader Optimization Lab

## Interface

O exemplo `crates/victory-gpu/examples/shader_lab.rs` compila um HLSL duas
vezes (`-O0` e `-O3`), grava DXIL e assembly, valida cada saída com `dxv.exe`,
calcula BLAKE3, conta instruções aproximadas e compara o bytecode. A ferramenta
usa somente `VICTORY_DXC` e `VICTORY_DXIL_VALIDATOR`; não altera PATH nem instala
ferramentas.

O caminho experimental do host está em `crates/victory-gpu/src/shader_compile.rs`.
Ele só é selecionado com `VICTORY_INTERNAL_DXC=1`, aceita perfis HLSL host e
reverte para D3DCompile em qualquer falha. Shaders capturados continuam no
tradutor `victory-shader`.

## Execução sintética

Shader `cs_6_6`, UAV estruturada, `numthreads(64,1,1)` e loop `[unroll]`:

- O0: 3.388 bytes, 29 instruções aproximadas, BLAKE3
  `830abb302f497f41d177add711c7a3303dbb3ef12f65bca8f9f1f6a53860ab8c`.
- O3: 3.156 bytes, 18 instruções aproximadas, BLAKE3
  `0524ceddbafdbb9969d7c52f9229de40c37ede88ff5ecf6af436281a3d2fe7c8`.
- Ambos foram aceitos por `dxv.exe`; 2.916 bytes diferiram.

Essa diferença confirma que o laboratório mede configurações distintas, mas
não prova equivalência nem ganho GPU. O benchmark Card Compare separado é o
responsável pela validação A/B/C com timestamps na RTX 3060.

## Limitações

Não foram promovidas alterações em Wave32/Wave64, FP16, atomics, shared memory,
ocupação ou registradores sem um caso de shader executado pelo Replay e uma
prova diferencial correspondente. A contagem de instruções é uma métrica de
triagem do assembly, não substitui Nsight ou contadores de ocupação.
