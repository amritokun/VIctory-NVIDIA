# Fase de compatibilidade e validação prática

Data da auditoria: 2026-11-28  
Branch: `experimental/engine-reconstruction`  
Commit avaliado: `62ac140` (`fix-non-interactive-launch-mode`)

## Escopo e regra de segurança

Esta fase adiciona uma auditoria estática de compatibilidade e uma preparação
para validação prática. O diretório externo informado pelo usuário foi lido
somente para metadados, inventário, hashes e assinaturas. Nenhum executável,
DLL, shader, arquivo `.rpf`, `.ttpf`, `.xvd` ou recurso gráfico desse diretório
foi carregado ou executado. Os arquivos originais permaneceram no local e não
foram copiados para o repositório.

O [asset-policy](docs/asset-policy.md) proíbe armazenar assets, executáveis,
shaders, dumps ou dados derivados de jogos no repositório. Por isso, este
relatório registra apenas metadados necessários para a decisão de segurança e
referências ao código da engine.

## Fase 1 — auditoria dos arquivos externos

### Resultado de procedência e autorização

Não foi possível confirmar a procedência nem a autorização de uso por uma
fonte confiável. O nome do diretório contém `CYBERLEEK`, o manifesto é de um
pacote Xbox extraído e não há licença, recibo, manifesto de distribuição
verificável ou assinatura confiável que vincule esta cópia ao usuário.

O manifesto local identifica `Grand Theft Auto VI`, `Rockstar Games`, versão
`1.0.2.1` e o executável `game_scarlett_master.exe`, mas isso é apenas uma
declaração de conteúdo do próprio diretório, não uma prova de autenticidade ou
licença.

**Decisão:** a execução prática foi bloqueada. A validação deve continuar com
cargas sintéticas autorizadas até que o usuário forneça confirmação verificável
de que a cópia é autorizada e íntegra. Não há base para iniciar o jogo por meio
do DIAG.

### Inventário estático

| Item | Resultado |
|---|---:|
| Arquivos recursivos | 224 |
| Dados em `data\` | 92 arquivos, 61.010.246.912 bytes |
| Dados em `pack\` | 42 arquivos, 31.972.763.840 bytes |
| Extensões principais | `.rpf`, `.ttpf`, `.dll`, `.exe`, `.bin`, `.png`, `.xvd` |
| Executáveis encontrados | `game_scarlett_master.exe`, `victory.exe`, `victory-diag.exe` |
| DLLs encontradas | 16, incluindo FidelityFX, Bink, GDK, runtime C++ e BVH |
| Marcadores `.fdmdownload` vazios | 108 |
| `Update.alignmentchunk` | 1 byte |

Os marcadores `.fdmdownload` de tamanho zero e o chunk de 1 byte são indícios
de conteúdo incompleto ou de uma extração interrompida. Sem um manifesto de
hash confiável da distribuição original, não é possível distinguir corrupção
de arquivos temporários legítimos.

### Assinaturas e hashes estáticos

Os hashes abaixo foram calculados sem executar os arquivos:

| Arquivo | Tamanho | SHA-256 | Assinatura |
|---|---:|---|---|
| `game_scarlett_master.exe` | 120.181.760 | `E95020B2FA4A721DB3DF59FDECF75621730AC559D8835252F6C3B658D5A08993` | Não assinado |
| `victory.exe` externo | 11.632.640 | `49CEBC4FAC51CEDE9C8CCA151C37F34C82D4733AA95093AB3BEA9AF9D60FBB33` | Não assinado |
| `victory-diag.exe` externo | 16.031.744 | `0CA8F7C1FCCEB70A6A3C6D5632A06F0506B9B6DAAA02F9D081BEC421E2A7B12F` | Não assinado |

As DLLs `concrt140.dll`, `msvcp140*.dll`, `vccorlib140.dll`, `vcomp140.dll`,
`vcruntime140*.dll`, `libHttpClient.GDK.dll` e `XCurl.dll` retornaram
`HashMismatch` na verificação Authenticode. Isso não prova sozinho que cada
arquivo esteja corrompido — uma extração/reempacotamento pode invalidar a
assinatura —, mas impede tratá-los como dependências confiáveis.

O SDK NVIDIA autorizado separado possui assinatura válida nas DLLs NVIDIA
principais, incluindo `nvngx_dlss.dll`, `sl.interposer.dll`, `sl.common.dll`
e `sl.dlss.dll`. Ele foi somente lido; não foi alterado nem baixado.

## Fase 2 — compatibilidade da engine

### Requisitos identificados

O documento [README-fxceless](docs/README-fxceless.md) registra Windows 10/11
x64, CPU com AVX2, Direct3D 12, Shader Model 6.6 e mesh shaders para o mundo.
O caminho de diagnóstico já validado anteriormente identificou a RTX 3060 e o
funcionamento de DirectX 12/Shader Model 6.8 no ambiente local. A solicitação
de “Xbox Series S” não corresponde ao hardware físico disponível nesta sessão;
os testes locais são de Windows x64 com a RTX 3060.

### Compatibilidade já implementada

- Menus, apresentação D3D12, compute, mesh pipelines, execução indireta,
  descriptors e cópia incremental de memória têm caminhos implementados.
- O runtime DIAG expõe painel e instrumentação de GPU por timestamps quando
  habilitados.
- O launcher mantém DLSS Performance, 1280x720 interno, saída de perfil 1440,
  limite de 30 FPS, pré-compilação, Frame Generation desligado e DXC desligado
  no processo filho. Ver [gameplay-launcher.ps1](tools/gameplay-launcher.ps1).
- A configuração isolada foi verificada com `target\diag\victory.exe config`,
  sem `game_dir`, retornando código 0 e diretórios temporários separados.

### Incompatibilidades e descartes observados no código

Os descartes abaixo são caminhos explícitos, não otimizações aprovadas:

1. [list.rs](crates/victory-gpu/src/list.rs) descarta `DispatchMeshX` quando o
   contador de grupos está em memória indireta. O próprio comentário indica
   que esse caso ainda precisa ser convertido para `ExecuteIndirect`.
2. [list.rs](crates/victory-gpu/src/list.rs) descarta `ExecuteIndirect` quando
   a assinatura não possui layout conhecido, os argumentos não são um buffer
   acessível ou o contador não pode ser lido. O contador diagnóstico registra a
   ocorrência, mas não transforma o comando em execução segura.
3. [pipeline.rs](crates/victory-gpu/src/pipeline.rs) descarta os draws das
   pipelines cujo shader não traduz para DXIL host.
4. [pipeline/make.rs](crates/victory-gpu/src/pipeline/make.rs) pode omitir um
   draw/dispatch quando a pipeline não fica pronta dentro do orçamento de
   preparação do frame.
5. [device.rs](crates/victory-gpu/src/device.rs) retorna `E_NOTIMPL` para um
   método de criação de pipeline cujo layout ainda não foi identificado. Isso
   é mais seguro que retornar sucesso sem PSO, mas deixa os draws dependentes
   sem execução.
6. [draw.rs](crates/victory-gpu/src/draw.rs) preserva descartes quando falta
   heap/slot de descriptor, memória titulada pronta ou view para um root UAV/SRV.
   Remover esses guards poderia produzir corrupção de recursos ou imagem.

O relatório histórico ainda registra mundo incompleto, superfícies sem
iluminação, geometria ausente, shaders não traduzidos e custos de frame na
ordem de centenas de milissegundos. Esses números são históricos e não foram
reinterpretados como medição desta fase.

## Fase 3 — testes executados

### Testes de engine executados e aprovados

- `cargo test --locked -p victory-gpu --lib indirect -- --nocapture`: 29
  aprovados, 0 falhas, 10 ignorados por serem medições de hardware.
- `cargo test --locked -p victory-gpu --lib pipeline -- --nocapture`: 26
  aprovados, 0 falhas. Um panic sintético de construção foi deliberadamente
  exercitado e tratado pelo worker; a suíte terminou aprovada.
- `target\diag\victory.exe config` em diretório temporário isolado: código 0,
  sem executar jogo e sem modificar caches existentes.
- Os testes completos anteriores permanecem registrados em
  [OTIMIZACAO-CONSOLIDADA](OTIMIZACAO-CONSOLIDADA.md): 459 testes do
  `victory-gpu`, 29 do `victory` e 9 do `victory-pipeline`, todos aprovados
  nos respectivos comandos já executados.
- `git diff --check`: aprovado.

### Testes não executados

- DIAG contra `game_scarlett_master.exe`: **não executado**, por procedência,
  autorização e integridade não confirmadas.
- Teste WARP com o conteúdo externo: **não executado** pelo mesmo motivo.
- Teste em Xbox Series S: **não executado**, pois não há hardware Xbox Series S
  acessível nesta sessão.
- FPS, frametime, 1% low, p95/p99, CPU por thread, GPU/VRAM, Submit Busy,
  GPU Busy, Copy Back, descriptors, pipelines, fences, transferências,
  draws descartados e falhas gráficas do jogo: **não medidos**. Não há números
  práticos que possam ser apresentados honestamente como resultado.

## Builds e integridade dos runtimes da engine

Os binários existentes foram verificados sem recompilação nesta fase:

| Perfil | Caminho | Tamanho | SHA-256 |
|---|---|---:|---|
| Original informado | `C:\Users\rilld\Downloads\victory.exe` | 11.632.640 | `49CEBC4FAC51CEDE9C8CCA151C37F34C82D4733AA95093AB3BEA9AF9D60FBB33` |
| Release | `target/release/victory.exe` | 11.501.056 | `7B3F7C73CC4684CB7786616C7AD2EC37515B20E6782DEFAEAAC3ACABC0795C7E` |
| DIAG | `target/diag/victory.exe` | 16.114.688 | `066925647058596C1FDDA618945EE38D9FFCD088B148B45A937A317491BB239D` |

## Conclusão e próximo desbloqueio

Nenhuma alteração de engine foi aprovada nesta fase. A compatibilidade está
parcialmente demonstrada por testes sintéticos e pela auditoria do código, mas
não há validação prática do jogo nem ganho de FPS comprovado. As metas de 15,
20 e 30 FPS permanecem não atingidas/não medidas.

Para desbloquear a Fase 3, é necessário fornecer confirmação verificável de
autorização e uma cópia íntegra, ou uma carga de teste autorizada que reproduza
os caminhos de GPU necessários. Somente depois disso o DIAG deverá ser iniciado
uma vez por execução, com `VICTORY_HOME`, cache, data e logs exclusivos, sem
downloads e sem alterar os arquivos originais.

## Rodada de implementacao sintetica - checkpoint atual

Nenhum arquivo externo auditado foi executado ou carregado nesta rodada. As
alteracoes ficaram restritas ao codigo da engine e ao launcher.

### Compatibilidade grafica

- [device.rs](crates/victory-gpu/src/device.rs) encaminha ao dispositivo
  D3D12 host as consultas de Shader Model e Options1-19, cujos layouts PC sao
  conhecidos. Options0 permanece na estrutura console especifica e consultas
  fora do conjunto revisado continuam em `E_NOTIMPL`.
- [list.rs](crates/victory-gpu/src/list.rs) converte `DispatchMeshX` indireto
  somente para um registro D3D12 de tres `u32`, sem flags nem payload extra.
  Metadados desconhecidos continuam no fallback seguro e sao diagnosticados.
- Falhas de `ExecuteIndirect`, descriptors, memoria titulada e root views
  recebem categorias DIAG estaveis. Os contadores continuam distinguindo
  original, agrupado, preservado e descartado.
- [draw.rs](crates/victory-gpu/src/draw.rs) mantem a selecao de descriptors
  equivalente, com armazenamento inline para listas pequenas e `Vec` somente
  quando ha spill; nenhuma dependencia ou escrita foi removida.

### Launcher

[gameplay-launcher.ps1](tools/gameplay-launcher.ps1) oferece selecao de Series
X/S e dos valores aceitos pelo CLI (`1440`, `1080to1440`, `4k`), preserva
`--non-interactive` somente no perfil experimental, cria logs por execucao em
`runs` e recusa uma segunda execucao enquanto o PID do perfil estiver ativo.
[gameplay-launcher.cmd](tools/gameplay-launcher.cmd) continua usando
`-NoProfile` e `-ExecutionPolicy Bypass` apenas no processo do launcher.

### Validacao efetivamente executada

| Comando | Resultado |
|---|---:|
| `cargo test --locked -p victory-gpu --lib --quiet` | 460 aprovados, 0 falhas, 37 ignorados |
| `cargo test --locked -p victory-gpu --features diagnostics --lib --quiet` | 516 aprovados, 0 falhas, 37 ignorados |
| testes WARP `warp_` | 13/13 aprovados |
| `cargo test --locked -p victory-gpu --features diagnostics --test replay` | 1/1 aprovado; imagem e hash iguais |
| `cargo test --locked -p victory --bin victory` | 29/29 aprovados |
| launcher `-SelfTest` | codigo 0; A/B, Series S e resolucao alternativa preparados, sem jogo |
| launcher `-SelfTestStreams` | `STREAM_SELFTEST=0` |
| per-lane fisico | 32 combinacoes passaram no hardware; WARP nao ofereceu wave 32 |

O Replay sintetico registrou 3 clamp passes como 3 de 4 registros, um mesh
draw indireto, imagem BLAKE3 `4aaec8b6026567d0` e zero descartes indevidos.
O benchmark Card Compare da RTX 3060 continua com o resultado anterior: o
`[unroll]` gera DXIL distinto, mas sem ganho reproduzivel fora da margem e nao
foi promovido como otimizacao.

### Falha nao aprovada no tradutor

`cargo test --locked -p victory-shader --lib` terminou com `292 passed; 1
failed; 5 ignored`. O caso
`emit::valu_tests::normalized_buffer_formats_load_correctly_rounded_quotients`
foi isolado: os formatos 0-3 passam e o formato 4 (entrada `(50, 10, false)`)
bloqueia dentro do dispatch e expira em 60 s. Uma execucao isolada confirmou
o bloqueio antes da assercao; ela foi interrompida para nao repetir dispatches
potencialmente presos. Esse formato permanece nao validado.

### Builds finais desta rodada

Os executaveis anteriores foram preservados em
`artifacts/compatibility-20261128/before-build/`. Os comandos pedidos foram
executados com sucesso:

| Perfil | Caminho completo | Tamanho | Data local | SHA-256 |
|---|---|---:|---|---|
| Release | `C:\Users\rilld\Downloads\Victory-NVIDIA-V28\target\release\victory.exe` | 11.491.328 | 2026-11-28 16:52:43 -03:00 | `E0F8B1CACA120A0C2EF4D1CDE5BBBDC593ABE0D95E542FA1B1F1D3EE84FB16D3` |
| DIAG | `C:\Users\rilld\Downloads\Victory-NVIDIA-V28\target\diag\victory.exe` | 16.091.648 | 2026-11-28 16:54:25 -03:00 | `6259098F5B54C014FA7F37B02CD103B62C8B63A59A00A603636D29CD94D2E3C4` |

O hash DIAG foi atualizado em [gameplay-launcher.ps1](tools/gameplay-launcher.ps1).

### Integridade externa

A auditoria encontrou 108 marcadores `.fdmdownload`; a verificacao estatica
encontrou 108 caminhos-base correspondentes e nao vazios (`missing=0`,
`base_empty=0`). Isso nao prova procedencia, licenca ou integridade
criptografica. Nenhum desses arquivos foi executado, carregado ou usado.

### Limitacoes

Ainda nao ha medicao de FPS de gameplay, cena urbana ou equivalencia grafica
do conteudo externo. Os resultados de descriptor e compatibilidade indireta
sao sinteticos e nao sao ganhos de gameplay. Assinaturas indiretas com varios
argumentos e metadados extras de `DispatchMeshX` continuam bloqueados por falta
de ABI identificado e testado.

### Fechamento da auditoria do launcher e do DIAG

Os testes focados das alteracoes desta rodada foram executados novamente: os
dois testes de `SelectedIndices`, o teste de categorias de falha indireta e o
teste de metadados de `DispatchMeshX` passaram (`4/4`). O `-SelfTest` e o
`-SelfTestStreams` do launcher continuam aprovados, sem iniciar o jogo.

O `-SelfTestGpu` nao foi aprovado. O DIAG atualizado confirmou o adaptador
`NVIDIA GeForce RTX 3060`, Shader Model 6.8, Streamline/DLSS e Frame Generation
desligado, mas `upscaler-check --device` nao encerrou dentro da janela
operacional depois de emitir `getOptimalSettings invalid size (0 x 0)`. Esse
resultado e registrado como timeout/bloqueio do caminho diagnostico, nao como
sucesso do launcher nem como ganho de desempenho. Nenhum arquivo externo foi
executado ou carregado e nenhuma biblioteca foi baixada.

O wrapper do launcher ja classifica `success`, `failure`, `timeout` e
`exit-code-unavailable`, captura o handle antes de `WaitForExit` e preserva
stdout/stderr separados. A captura de logs em tempo real foi validada com o
`SelfTestStreams`, inclusive para prompts sem quebra de linha. O bloqueio
observado no DIAG deve ser investigado no caminho nativo de `upscaler-check`,
sem transformar timeout em aprovacao.

## Rodada de estabilizacao, compatibilidade e desempenho - 2026-11-28

### DLSS/Streamline

Foi feita uma comparacao controlada entre o DIAG anterior preservado em
`artifacts/deep-opt-20261128/before-build/victory-diag-before.exe` e o DIAG
atual. Ambos identificaram a RTX 3060, Shader Model 6.8 e o SDK Streamline
2.14.16, e ambos pararam depois de `getOptimalSettings invalid size (0 x 0)`.
Isso demonstra que o timeout nao foi introduzido pelo encaminhamento adicional
de consultas D3D12 em [device.rs](crates/victory-gpu/src/device.rs).

O caminho diagnostico foi refinado para solicitar somente o modo DLSS pedido,
registrar o modo/render/output antes da chamada e respeitar
`VICTORY_FRAMEGEN=0`. A chamada que expira e
`slDLSSGetOptimalSettings` para Performance, 1280x720 -> 2560x1440; nao ha
retorno observavel para a criacao de recursos, avaliacao ou encerramento nessa
execucao. O launcher usa timeout controlado, captura o processo-filho,
preserva stdout/stderr e classifica o resultado como `timeout`; nao baixa DLLs
nem desativa DLSS como solucao definitiva.

### Compatibilidade e testes

- `cargo test --locked -p victory-gpu --lib --quiet`: 462 aprovados, 0 falhas,
  37 ignorados.
- `cargo test --locked -p victory-gpu --features diagnostics --lib --quiet`:
  518 aprovados, 0 falhas, 37 ignorados.
- `cargo test --locked -p victory --bin victory --quiet`: 29 aprovados, 0
  falhas.
- Regressões focadas de Streamline, SelectedIndices, categorias indiretas e
  DispatchMeshX: 8 + 2 + 2 + 1 + 1 + 1 casos aprovados.
- O novo teste
  `normalized_2_10_10_10_unorm_lowers_and_validates_without_dispatch` passou;
  lowering produziu DXIL de 2272 bytes e a validação ocorre antes de qualquer
  loop de dispatch.
- A execução física dos casos per-lane já registrada passou nas 32 combinações
  disponíveis na RTX 3060; WARP não expôs wave32.
- A suíte completa de `victory-shader` não foi aprovada. A execução controlada
  mais recente ficou no runner de equivalência com filhos de teste ativos e
  foi encerrada após a janela operacional; o caso conhecido do formato 4
  `(50, 10, false)` continua bloqueando durante a sequência de dispatches,
  embora tradução, criação de pipeline e os marcos iniciais de execução
  tenham sido alcançados. O processo foi encerrado por IDs específicos do
  runner, sem tocar no runtime do jogo.

### Launcher

[gameplay-launcher.ps1](tools/gameplay-launcher.ps1) agora permite escolher
explicitamente o build B Release ou DIAG, bloqueia A e B simultaneamente
(incluindo o processo auxiliar de preload), exporta o painel para um arquivo
isolado e referencia o SHA-256 DIAG atual. Os testes efetivos foram:

- `-SelfTest`: código 0; seleção Release/DIAG, preparação A/B e exportação
  executadas sem iniciar o jogo.
- `-SelfTestStreams`: `STREAM_SELFTEST=0`; stdout/stderr sem quebra de linha e
  prompt detectado pelo timer da UI.
- `-SelfTest -SelfTestGpu -GpuDiagnosticTimeoutSeconds 5`: encerramento
  controlado com código 1 e resultado `timeout`; nenhum processo residual.
- `git diff --check`: código 0; somente o aviso normal de conversão LF/CRLF do
  PowerShell foi emitido.

### Builds preservados e atuais

Os binários anteriores foram preservados em
`artifacts/stabilization-build-backup-20261128-1800/`:

- Release anterior: 11.491.328 bytes, SHA-256
  `E0F8B1CACA120A0C2EF4D1CDE5BBBDC593ABE0D95E542FA1B1F1D3EE84FB16D3`.
- DIAG anterior: 16.087.040 bytes, SHA-256
  `A676F549586AAA8A1FCE4974924DC5D8401AB9B7B441A156FCCCF0C347480EE4`.

Os binários produzidos a partir do working tree atual são:

| Perfil | Caminho | Tamanho | SHA-256 |
|---|---|---:|---|
| Release | `C:\Users\rilld\Downloads\Victory-NVIDIA-V28\target\release\victory.exe` | 11.520.512 | `8B6E444CF76837C659920723473DCCB45473E345BD823F643A95D0036393BD5D` |
| DIAG | `C:\Users\rilld\Downloads\Victory-NVIDIA-V28\target\diag\victory.exe` | 16.087.040 | `098E15C38138BDECAE00EF3324CAB98F63B3281604E12D20B47CC3131D554FC5` |

Esses hashes correspondem ao código compilado do working tree no branch
`experimental/engine-reconstruction`, cujo HEAD ainda é
`62ac140cb8980fa79522f9fc57b042169e4a5234`; há alterações locais pendentes,
portanto não foram apresentados como artefatos de um commit novo.

### Limitações e decisão

Não houve execução do conteúdo externo, gameplay, download de SDK ou alteração
de Windows, driver, DRM, save, cache original ou DLL oficial. Não há ganho de
FPS de gameplay comprovado e a meta de 30 FPS não foi declarada atingida. O
timeout DLSS e o formato 4 do teste shader permanecem bloqueios técnicos
abertos; as correções de diagnóstico e de launcher foram mantidas porque
melhoram observabilidade e segurança, não porque omitem trabalho gráfico.

### Checkpoint de versionamento e builds finais

O erro de nome duplicado do backup foi corrigido em
`artifacts/stabilization-build-backup-20261128-1800/`. Os arquivos reais são
`victory-release-before.exe` (Release preservado de
`compatibility-20261128`, SHA-256 `7B3F7C73CC4684CB7786616C7AD2EC37515B20E6782DEFAEAAC3ACABC0795C7E`)
e `victory-diag-before.exe` (DIAG, SHA-256
`A676F549586AAA8A1FCE4974924DC5D8401AB9B7B441A156FCCCF0C347480EE4`). O
Release que foi sobrescrito pelo backup antigo não existe mais naquela pasta e
não foi declarado como recuperado.

O runner shader foi versionado em `d73a197` e passou os 1.024 casos; o ABI
DLSS/Streamline em `f31ad08`; o launcher em `fceac6b`; a compatibilidade D3D12
em `920171e`; os backups em `4ee115f`; e os relatórios em `1ca0fc1`. O hash
esperado do DIAG foi atualizado no launcher após a compilação do novo HEAD.

Builds finais do commit `1ca0fc1f75af72e92589b45d46ad4c2f98d79e5b`:

| Perfil | Caminho | Tamanho | SHA-256 |
|---|---|---:|---|
| Release | `C:\Users\rilld\Downloads\Victory-NVIDIA-V28\target\release\victory.exe` | 11.520.512 | `4803386206ACA35F2850B88A31C1028D9995B64B58BD80041BB7EE8F5927D140` |
| DIAG | `C:\Users\rilld\Downloads\Victory-NVIDIA-V28\target\diag\victory.exe` | 16.087.040 | `E59EDA404A9095A1EEAE47D339F6549D75D99207FFAA27B716353926B070A4ED` |

### Validação final do runner e regressões

O runner em lote foi exercitado com todos os casos previstos, sem truncamento
por padrão: `victory-shader` terminou com **294 aprovados, 0 falhas e 5
ignorados** em 277,10 s. Os casos WARP incompatíveis com wave32 foram
reportados como não suportados, não como aprovados. O caso normalizado
`(50, 10, false)` foi executado no hardware e em WARP; a equivalência do
runner legado e do runner em lote foi verificada com os mesmos casos e saídas.

No ensaio controlado de 64 casos, a mediana do runner legado foi 4,841 s e a
do runner em lote 0,797 s. Isso é redução do custo do **harness de teste**, não
ganho de FPS no jogo; não foi promovido como otimização de gameplay.

O diagnóstico DLSS continua expirando dentro de
`slDLSSGetOptimalSettings` para Performance 1280x720 -> 2560x1440, com Frame
Generation desligado. O launcher retorna falha controlada nesse timeout e
`-SelfTest`/`-SelfTestStreams` passaram. Não houve execução do jogo, download,
alteração de DLL, driver, Windows, DRM, save ou cache original.
