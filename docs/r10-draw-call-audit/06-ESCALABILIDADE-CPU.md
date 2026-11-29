# Escalabilidade da CPU

Use `C = F + d*D + b*B + r*R + p*P + l*L + s*S + I`. D são operações gravadas por classe, B são bindings efetivamente processados, R são recursos/faixas alterados, P são páginas ou bytes (e densidade do diff), L são listas, S são submissões e I representa interferência, espera e interações como overlap de ranges e cache. F contém custo fixo por frame. Ajustar preparação serial, gravação crítica e CPU total separadamente. Separar mediana e p95, warm-up, streaming e trocas de PSO. O modelo é local a um regime e não deve forçar intercepto zero.

| Operações/frame | Extrapolação aritmética 7,5–8,3 µs | 33,33 ms / operações |
|---:|---:|---:|
| 4.000 | 30,00–33,20 ms | 8,33 µs |
| 6.000 | 45,00–49,80 ms | 5,56 µs |
| 8.263 | 61,97–68,58 ms | 4,03 µs |
| 10.000 | 75,00–83,00 ms | 3,33 µs |
| 12.000 | 90,00–99,60 ms | 2,78 µs |

A coluna histórica impõe proporcionalidade e mistura constante, incluindo custo fixo, por binding e por submit embutidos na razão de 45–50 ms sobre ~6.000. Uma única razão não identifica inclinação. Mistura de mesh/compute, EI, streaming, working set e páginas alteradas podem mover `C` sem mover D. Para validar linearidade, coletar as cinco faixas em trechos repetíveis, estratificar por perfil/estado de residência e ajustar modelos aninhados com/sem D, testar resíduos e prever em runs separados. Correlação forte B×D impede atribuição causal sem variação independente.

4,03 µs distribui o período inteiro entre uma unidade que mistura comandos; CPU e GPU podem sobrepor-se. Mesmo no modelo ideal o teto de d seria `(33,33 - F - demais termos)/8.263`, usando o orçamento exclusivo da cadeia CPU, mais curto se houver uma cauda serial. Do envelope de 75 ms precisam sair 25 ms para 20 FPS, 35 para 25 FPS, 41,67 para 30 FPS. Isso mede redução de **frame**, não de CPU interna.

Para uma cadeia CPU medida em C ms e cauda exclusiva E, redução necessária dessa cadeia para 20/25/30 é `max(0,C+E−50/40/33,33)` respectivamente. Se o cenário linear hipotético de 61,97–68,58 ms fosse a cadeia completa, sem cauda, seriam 11,97–18,58 / 21,97–28,58 / 28,64–35,25 ms. Esses valores são condicionais, e GPU/residência também precisam caber no orçamento. Se uma trilha provar G+E ≥ 63 ms, CPU sozinha não chega a 20 FPS.
