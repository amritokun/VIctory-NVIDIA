# Comparativo Fase B

Captura: `Downloads/V28-Capture-Cidade-20261128-041026/capture-2093`  
Executável: `target/diag/victory.exe` atualizado  
Cada linha: 10 repetições com `--timing detailed`; imagens: `fase-b-validation-20261128/`.

| Configuração | Mediana GPU | Dispatches | Card Compare | Clamps | Barreiras | PSNR | Hash da imagem | Descartes/falhas |
|---|---:|---:|---:|---:|---:|---:|---|---|
| Baseline após build | 54,84 ms | 1194 | 666 / 6,41 ms | 181 / 0,84 ms | 2888 / 0,61 ms | 40,5 dB | `ab7787355bfcc0aa6` | 0 / 0 |
| Batch Clamps 1 | 54,68 ms | 1194 | 666 / 6,61 ms | 181 -> 0; 0 records | 2888 / 0,63 ms | 40,5 dB | `e539b5777fd3201d` | 0 / 0 |
| Batch Clamps 2 | 53,57 ms | 1194 | 666 / 6,61 ms | 181 -> 0; 0 records | 2888 / 0,80 ms | 40,5 dB | `d9b5f12007d61fd8` | 0 / 0 |
| Skip Hash Passes (diagnóstico) | 47,28 ms | 1194 | 0; 666 omitidos | 181 / 0,84 ms | 2888 / 0,60 ms | 40,5 dB | `3912fbba3220fb94` | 666 omitidos / 0 |
| Merge Barriers | 53,45 ms | 1194 | 666 / 6,25 ms | 181 / 0,84 ms | 1674 / 0,39 ms; 1137 unidos | 40,5 dB | `244a90e88101bb34` | 0 / 0 |
| Combinado diagnóstico | 42,36 ms | 1194 | 0; 666 omitidos | 181 -> 0; 0 records | 1674 / 0,38 ms | 40,5 dB | `c2c4ecb2ab90931d` | 666 omitidos / 0 |

O baseline anterior à alteração foi 54,81 ms; o baseline após a compilação foi 54,84 ms. Isso não prova regressão ou ganho do shader porque o DXIL antigo da captura foi replayado. O `rehash_runs` anterior marcou 54,03 ms, mas não alterou os 666 passes e não foi promovido.

Memória observada: aproximadamente 10,3 GB de VRAM e 5,65 GB de memória de processo. A captura reportou 6204 listas de outra fila, 2 waits não gravados e 10 clears não gravados; limitações iguais entre cenários.

`Skip Hash Passes` e o combinado que o inclui não são otimizações aceitáveis, pois removem trabalho necessário. `Merge Barriers` reduziu chamadas sem alterar o número de comandos de trabalho e permanece um experimento válido de replay, mas não faz parte do commit do shader. Batch Clamps não encontrou consumidores compatíveis e caiu no fallback que preserva as listas.
