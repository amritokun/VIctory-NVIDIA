# Fase A - Replay / Batch Clamps

Data: 2026-11-28  
Branch: `experimental/v28-optimization`

## Escopo e preservacao

Nao havia `AGENTS.md` no repositorio. As instrucoes externas de
`C:\Users\rilld\.codex\RTK.md` foram seguidas. Nenhum driver, registro, arquivo
do jogo, DRM, save, cache ou arquivo da captura foi alterado.

Foram investigados integralmente os arquivos solicitados:

- `crates/victory-gpu/src/replay/edit.rs`
- `crates/victory-gpu/src/replay/play.rs`
- `crates/victory-gpu/src/replay/wire.rs`
- `crates/victory-gpu/src/indirect.rs`
- `crates/victory-gpu/src/indirect/batch.rs`
- `crates/victory-gpu/tests/replay.rs`

## Causa encontrada

`edit::batch_clamps` removia os comandos do clamp e, quando encontrava um
`Cmd::Indirect` associado depois que `open` havia sido fechado por uma
dependencia/barreira, executava `continue`. O `Indirect` original era perdido.
Esse caminho podia produzir uma medicao menor por omissao de trabalho grafico.

Na captura `capture-2093`, o experimento original mostrou `181 clamp passes
became 104, of 0 records`. Isso nao prova uma otimizacao: os clamps aparecem no
fluxo serializado, mas nao ha consumidores `Cmd::Indirect` agrupaveis na mesma
lista processada. Sem uma transacao/fallback, a remocao dos clamps era ganho
artificial.

`wire.rs` preserva corretamente o formato, limites e argumentos de `Indirect`.
`indirect.rs` e `indirect/batch.rs` mantem o orcamento do shader, a tabela de
jobs e as barreiras UAV/transicao. O problema era o editor nao verificar que
existiam registros produzidos antes de substituir a lista.

## Implementacao da Fase A

Em `replay/edit.rs`:

- `Indirect` sem lote aberto e preservado literalmente;
- se clamps foram encontrados mas `jobs == 0`, a lista original inteira e
  devolvida, incluindo clamps e barreiras;
- foram adicionados contadores `original`, `grouped`, `preserved` e `discarded`;
- listas sem clamps tambem contam indirects preservados.

Em `replay/play.rs`:

- `Report::valid` impede que experimento invalido seja tratado como ganho;
- descarte de comando ou falha na criacao de recursos sinteticos invalida o
  relatorio;
- ausencia de registros produz nota explicita de fallback e nao cria batch
  vazio;
- o relatorio imprime os quatro contadores.

Em `apps/victory/src/replay.rs`, a diferenca em ms so e impressa quando os dois
relatorios sao validos.

Em `tests/replay.rs` e nos testes unitarios de `edit.rs`:

- regressao para dependencia que fecha lote antes do `Indirect`;
- regressao para clamp sem consumidor, exigindo lista intacta;
- regressao para lote parcialmente preenchido;
- invariantes `original == grouped + preserved` e `discarded == 0` nos casos
  validos;
- replay integrado verifica validade e ausencia de descarte.

## Validacao executada

Compilado:

- `cargo check -p victory-gpu --features diagnostics --target x86_64-pc-windows-msvc` - aprovado.
- `cargo build --locked --profile release -p victory` - aprovado.
- `cargo build --locked --profile diag -p victory --features diagnostics` - aprovado; este e o DIAG usado nos benchmarks.
- `cargo test -p victory-gpu --features diagnostics --test replay --no-run` - aprovado, mas apenas compilacao.

Executado e aprovado:

- `cargo test -p victory-gpu --features diagnostics --lib replay::edit::tests -- --nocapture` - 7/7.
- `cargo test -p victory-gpu --features diagnostics --test replay -- --nocapture` - 1/1; replay D3D12 real. O teste reportou 5 indirect draws, 6 dispatches, 3 clamps, 28 barreiras e 1 draw, com imagem/hashes iguais ao apresentado (`inf dB`, hash `4aaec8b6`).
- `cargo test -p victory-gpu --features diagnostics --lib indirect::tests::warp -- --nocapture` - 9/9 testes WARP de batch/clamp/hash/count.
- `cargo test -p victory-gpu --features diagnostics --lib inplace::tests::warp -- --nocapture` - 2/2 testes WARP de memoria/in-place.
- `git diff --check` - aprovado.

Nao executado: uma passagem dedicada de toda a suite `cargo test --workspace` e
uma captura independente especificamente no RTX 3060. A integracao D3D12 foi
executada no adaptador disponivel; a captura solicitada tambem foi reproduzida
nesse ambiente. Nao houve falha de teste, mas a identificacao exata do
adaptador fisico nao foi registrada pelo replay.

## Benchmark da captura existente

Captura: `C:\Users\rilld\Downloads\V28-Capture-Cidade-20261128-041026\capture-2093`  
Hardware prioritario informado: Ryzen 7 5700X, RTX 3060 12 GB, 24 GB DDR4
3200, NVMe.

As imagens novas foram gravadas somente em `fase-a-validation-20261128/`, fora
da captura. Cada variante teve 10 loops e o valor abaixo e a mediana reportada
pelo DIAG.

| Execucao | Tempo | PSNR | Hash BLAKE3 prefixo | Resultado |
|---|---:|---:|---|---|
| baseline original | 55,58 ms | 40,5 dB | `1bf0a4963fc2b27a` | valido; 75 submissions, 360 lists, 38510 resources, 1069 pipelines |
| Batch Clamps 1 | 49,94 ms | 40,5 dB | `bbe6c7b77abe677f` | fallback; 181 -> 0, 0 records; listas originais preservadas |
| Batch Clamps 2 | 54,55 ms | 40,5 dB | `120d0a500ab57cb7` | fallback; 181 -> 0, 0 records; listas originais preservadas |
| Skip Hash Passes | 50,21 ms | 40,5 dB | `2f0dbce8a7f1fddc` | somente diagnostico; omitiu 666 dispatches |
| Merge Barriers | 56,00 ms | 40,5 dB | `6d93587bb09690b0` | valido; juntou 1137 chamadas de barreira |
| combinado (batch 1 + skip hash + merge) | 52,86 ms | 40,5 dB | `7ee7e47dce9c044b9` | diagnostico; fallback batch + 666 dispatches omitidos + 1137 barreiras unidas |

Nenhuma das seis execucoes teve falha de processo ou operacao descartada. Para
Batch Clamps 1, Batch Clamps 2 e combinado, os contadores foram `0 original,
0 grouped, 0 preserved, 0 discarded`: nao houve consumidor indirect na lista
em que os clamps foram encontrados. O fallback transacional devolveu as listas
originais antes de aplicar a transformacao. Portanto nao ha ganho de batch
valido nesta captura.

`Skip Hash Passes` e explicitamente somente diagnostico: o tempo menor nao pode
ser promovido a otimizacao porque remove trabalho (`666` dispatches). O hash
registrado no capture foi `f18e76ad7a4b6616` em todas as variantes. Os hashes
das imagens internas dos 10 loops permaneceram em PSNR 40,5 dB; os prefixos
variaram por loop, como esperado da captura que nao e byte-a-byte identica a
apresentacao.

A captura reporta limitacoes independentes desta fase: 10 chamadas
`ClearUnorderedAccessViewUint` nao gravadas, 6204 listas enviadas para outra
fila e 2 waits da fila de desenho nao reproduzidos. Os hashes/PSNR sao usados
para detectar regressao entre variantes, nao para declarar igualdade com a
apresentacao original.

## Auditoria de compatibilidade e fallback

O batch da engine (`indirect/batch.rs`) pressupoe uma tabela de jobs preenchida
enquanto a gravacao continua: o dispatch le a tabela larga e cada `Indirect`
posterior aponta para o registro clamped no scratch. `draw.rs` mantem a janela
de dependencia entre clamp, barreira que torna o scratch legivel e consumidores.
O editor de replay opera uma `Vec<Cmd>` por lista serializada; nao reconstrói as
6204 listas de outra fila nem waits de swap chain que a captura nao preservou.

Assim, os 181 clamps de `capture-2093` sao passes presentes no fluxo, mas seus
consumidores nao estao disponiveis na mesma lista e nao podem preencher a tabela
de jobs com seguranca. `wire.rs` nao e a causa: o formato e os argumentos de
`Cmd::Indirect` chegam intactos. A incompatibilidade e de escopo/dependencia do
replay com os lotes existentes na engine. Sem consumidor agrupavel, remover o
clamp seria omissao de trabalho, nao otimizacao.

O fallback foi auditado em lista com clamp sem consumidor, consumidor depois de
barreira que fecha o lote e lote parcialmente preenchido com comandos indiretos.
O comando original e preservado quando nao ha lote aberto; se nenhum job foi
produzido, a lista completa (clamps, barreiras, dependencias e argumentos) e
restaurada. Os testes exigem `original == grouped + preserved` e `discarded ==
0`; qualquer descarte ou falha na construcao do recurso sintetico marca o
relatorio como invalido.

## Decisao

Nesta captura a Fase A nao demonstrou um batch valido. O codigo agora recusa o
ganho artificial e conserva imagem/operações originais. A Fase B nao foi
iniciada. Um proximo estudo precisaria de captura em que consumidores
`Indirect` estejam presentes e correlacionados aos clamps, com validacao
independente no WARP e no RTX 3060.
