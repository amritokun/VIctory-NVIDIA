# Primeiro teste de gameplay isolado

Preparado para o commit `4a404448c15ee43e77794a1991828f8d6e57c543` na branch
`experimental/engine-reconstruction`. As pesquisas H--J ficam suspensas nesta
etapa; este material não contém otimizações novas.

## Correção do launcher no Windows PowerShell 5.1

O erro `System.Object[] does not contain a method named op_Subtraction` vinha
da antiga construção da linha de posicionamento do botão Browse:
`New-Object System.Drawing.Point(725, $box.Top - 1)`. No PowerShell 5.1, a
forma posicional parentizada podia vincular os valores como um `Object[]` antes
de aplicar a subtração. O launcher agora calcula `$buttonTop` como `[int]`
antes de construir o ponto e usa `New-Object -ArgumentList` tipado para todos
os `Point`, `Size` e `Font`.

O [gameplay-launcher.ps1](./tools/gameplay-launcher.ps1) foi aberto
efetivamente no Windows PowerShell 5.1. A árvore UI Automation confirmou os
campos de executáveis A/B/jogo, seleção de perfil, configuração, status e
botões. O processo foi fechado após a verificação; nenhum jogo foi iniciado.
O [gameplay-launcher.cmd](./tools/gameplay-launcher.cmd) chama explicitamente
o Windows PowerShell do sistema com `-ExecutionPolicy Bypass` somente para esse
processo e não altera permanentemente a política de execução.

O modo interno `-SelfTest` preenche executáveis de teste, aciona os eventos
reais de verificação e preparação e cria os manifestos A/B sem iniciar nenhum
runtime. A raiz preferida continua sendo
`%LOCALAPPDATA%\Victory-GameplayTest-20261128`; se o ambiente negar essa
localização, o launcher usa uma pasta equivalente sob `%TEMP%`, sempre fora do
repositório e separada por perfil.

Validação realizada no Windows PowerShell 5.1: a janela foi aberta diretamente
e pelo `.cmd`; os controles ficaram distribuídos pela área cliente, os eventos
de verificação calcularam os três hashes e os manifestos A/B foram criados.
O botão de seleção usa um `OpenFileDialog` real e callbacks fechados com
`GetNewClosure()`. O provedor de automação disponível neste ambiente não
ofereceu padrões Invoke/Value para controles WinForms entre processos, então a
seleção física de um arquivo pelo harness não pôde ser automatizada; o caminho
manual pelo botão permanece o fluxo suportado. Nenhum processo `victory.exe`
foi iniciado durante esses testes.

## Como iniciar

Abra [gameplay-launcher.cmd](./tools/gameplay-launcher.cmd) por duplo clique.
O launcher não inicia o jogo ao ser aberto. Na janela:

1. Selecione o executável da cópia autorizada do jogo.
2. Selecione o executável original V28 para o perfil A.
3. Confirme o executável experimental DIAG para o perfil B.
4. Use `Verify paths and hashes` e então `Start selected profile`.

O perfil selecionado será iniciado somente após o botão ser pressionado. Cada
perfil recebe um `VICTORY_HOME`, cache, dados, manifesto e logs próprios em
`%LOCALAPPDATA%\Victory-GameplayTest-20261128\A-original` ou
`B-experimental`. A cópia do jogo e os dados existentes em `%LOCALAPPDATA%\victory`
não são alterados. Se `%LOCALAPPDATA%` não puder ser gravado, a mesma estrutura
é criada sob `%TEMP%`. O launcher apenas lê a DLL de Streamline existente,
quando disponível.

## Configuração efetiva

O launcher usa somente opções existentes no CLI de `victory`:

- `--res 1440` e `--dlss performance`: o caminho existente do código produz
  cena interna 1280x720 no perfil 1440.
- `--fps 30`.
- `--no-framegen-ready`: Frame Generation permanece desligado.
- `--preload`: executa a pré-compilação suportada antes do jogo.
- `--set VICTORY_PANEL=1`: painel F3 habilitado.
- `VICTORY_INTERNAL_DXC=0`, com variáveis DXC removidas do processo filho.
- O helper existente `scripts/fullscreen.ps1` é opcional e só é acionado após
  o usuário iniciar um perfil.

O projeto não possui uma opção CLI para escolher qualquer resolução nativa do
monitor. Portanto, “saída nativa” só coincide automaticamente quando o monitor
usa a saída do perfil 1440; o helper de janela ajusta o tamanho da janela ao
monitor sem modificar o jogo.

## Binários verificados

No momento da preparação:

| Perfil | Caminho | Tamanho | SHA-256 |
| --- | --- | ---: | --- |
| B experimental DIAG | `target/diag/victory.exe` | 16.111.104 bytes | `CA1938D03FAD11FDDD133AB91AEA375F88C37B25A0776E8BF6CF46AC3385BF6E` |
| Release disponível | `target/release/victory.exe` | 11.516.928 bytes | `B46FD0E2B58B3B93C5BC55A290524976ADB1F5D0C1148CD56F3CD54D3BEAE28D` |

Não foi encontrado um executável V28 original separado no diretório `target`.
Por isso o perfil A exige seleção explícita; nenhum binário foi tratado como
“original” por suposição.

Dependências adicionais não são instaladas pelo launcher. Se
`sl.interposer.dll` não estiver em `nvidia-sdk/Streamline/bin/x64` ou no SDK
local existente, o próprio runtime informará que DLSS não está disponível.

## O que registrar manualmente

Durante cada perfil, use o painel F3 e os logs do manifesto para registrar FPS
real, frametime, 1% low, P95/P99, CPU/GPU, RAM, VRAM dedicada/compartilhada,
preparação de comandos, execução GPU, shader compilation, descriptors,
transferências e falhas gráficas. Os logs ficam nos diretórios de cada perfil;
as imagens e saves do jogo não são copiados nem sobrescritos.

## Diagnóstico NVIDIA sem iniciar o jogo

O launcher procura e valida primeiro o SDK autorizado em
`C:\Users\rilld\Downloads\Victory-NVIDIA-Teste\NVIDIA-SDK\bin\x64`, além dos
caminhos isolados do repositório e de `%LOCALAPPDATA%`. Os arquivos essenciais
são `sl.interposer.dll`, `sl.common.dll`, `sl.dlss.dll` e `nvngx_dlss.dll`.
O botão `Diagnóstico GPU (sem jogo)` cria `B-gpu-diagnostic`, gera um
`victory.toml` isolado, executa `config` e depois
`upscaler-check --device` com `VICTORY_STREAMLINE_DIR`, `VICTORY_DLSS=1`,
`VICTORY_DLSS_MODE=performance` e Frame Generation desligado. stdout, stderr,
o log do Streamline, exit code, CPU, timeout, diretório de trabalho e caminhos
efetivos ficam no manifesto desse diretório.

Na validação de 28/11/2026 o runtime identificou efetivamente a RTX 3060 e
carregou Streamline 2.14.16/DLSS. O processo de `upscaler-check --device`
parou no caminho existente de `getOptimalSettings` com `0 x 0` e foi encerrado
pelo timeout controlado; isso é registrado como falha diagnóstica, nunca como
sucesso. O jogo não foi iniciado e nenhuma DLL foi baixada.
