# Revisão automática da documentação / automatic documentation review.
# Uso: powershell -ExecutionPolicy Bypass -File scripts\check-docs.ps1
# Exit 0 = tudo certo; exit 1 = há falhas (todas listadas).

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$utf8 = New-Object System.Text.UTF8Encoding($false, $true)   # lança erro em bytes inválidos

$docs = @(
  'README.md', 'README.en.md', 'CONTRIBUTING.md', 'CREDITS.md', 'SECURITY.md', 'CHANGELOG.md',
  'docs/DIAGNOSTICS.md', 'docs/TESTING.md', 'docs/ROADMAP.md', 'docs/FORK-ARCHITECTURE.md',
  'docs/upstream/README.md'
)
$failures = New-Object System.Collections.Generic.List[string]
function Fail($msg) { $script:failures.Add($msg) }

# Padrões típicos de mojibake (UTF-8 lido como cp1252/latin-1)
$mojibake = '(?:Ã[\u0080-\u00BF]|Â[\u0080-\u00BF]|â€|â‰|â†|Ð[\u0080-\u00BF])'

function Get-Slug([string]$heading) {
  $s = $heading.ToLowerInvariant().Trim()
  $s = [regex]::Replace($s, '[^\p{L}\p{N}\s_-]', '')
  return ($s -replace '\s', '-')
}
function Get-Anchors([string]$text) {
  $set = @{}
  foreach ($m in [regex]::Matches($text, '(?m)^#{1,6}\s+(.+?)\s*$')) {
    $set[(Get-Slug $m.Groups[1].Value)] = $true
  }
  return $set
}

$texts = @{}
foreach ($d in $docs) {
  $path = Join-Path $root ($d -replace '/', '\')
  if (-not (Test-Path $path)) { Fail "ausente: $d"; continue }
  $bytes = [IO.File]::ReadAllBytes($path)
  if ($bytes.Length -ge 3 -and $bytes[0] -eq 0xEF -and $bytes[1] -eq 0xBB -and $bytes[2] -eq 0xBF) { Fail "${d}: tem BOM" }
  try { $t = $utf8.GetString($bytes) } catch { Fail "${d}: bytes UTF-8 inválidos"; continue }
  $texts[$d] = $t
  if ($t.Contains([char]0xFFFD)) { Fail "${d}: caractere de substituição U+FFFD" }
  if ($t -match $mojibake) { Fail "${d}: mojibake: $($matches[0])" }
  if ($t -match 'C:\\Users\\|/home/[a-z]') { Fail "${d}: caminho pessoal absoluto" }
  if ($t -match '[A-Za-z0-9._%+-]+@(?!users\.noreply\.github\.com)[A-Za-z0-9.-]+\.[A-Za-z]{2,}') { Fail "${d}: e-mail fora do noreply: $($matches[0])" }
  if ($t -match '\t') { Fail "${d}: tabulação (use espaços)" }
}

# Links relativos e âncoras
foreach ($d in $texts.Keys) {
  $dir = Split-Path -Parent (Join-Path $root ($d -replace '/', '\'))
  foreach ($m in [regex]::Matches($texts[$d], '\]\(([^)\s]+)\)')) {
    $link = $m.Groups[1].Value
    if ($link -match '^(https?:|mailto:)') { continue }
    $file, $anchor = $link.Split('#', 2)
    if ($file -eq '') { $target = $d } else {
      $abs = [IO.Path]::GetFullPath((Join-Path $dir ($file -replace '/', '\')))
      if (-not (Test-Path $abs)) { Fail "${d}: link quebrado -> $link"; continue }
      $target = $abs.Substring($root.Length).TrimStart('\') -replace '\\', '/'
    }
    if ($anchor -and $target -like '*.md') {
      $tpath = Join-Path $root ($target -replace '/', '\')
      $tt = [IO.File]::ReadAllText($tpath, $utf8)
      if (-not (Get-Anchors $tt).ContainsKey($anchor)) { Fail "${d}: âncora inexistente -> $link" }
    }
  }
}

# Paridade PT/EN: mesmo número de seções
if ($texts['README.md'] -and $texts['README.en.md']) {
  $h1 = ([regex]::Matches($texts['README.md'], '(?m)^##\s')).Count
  $h2 = ([regex]::Matches($texts['README.en.md'], '(?m)^##\s')).Count
  if ($h1 -ne $h2) { Fail "README PT/EN: $h1 seções x $h2 seções" }
}

# Dados que precisam aparecer nos dois READMEs, com a mesma leitura
$must = @('RTX 5070 Ti', '621.40', '29[.,]3', '7[.,]9', '1[.,]5', '23[.,]7', '24[.,]8', '3[.,]878', '88[.,.]564')
foreach ($f in 'README.md', 'README.en.md') {
  if (-not $texts[$f]) { continue }
  foreach ($pat in $must) { if ($texts[$f] -notmatch $pat) { Fail "${f}: falta dado $pat" } }
}

# Testes: contagens declaradas não podem divergir entre PT e EN
foreach ($pat in @('launcher-core[^\n]{0,40}68', 'wave64[^\n]{0,40}25', 'diagnostics[^\n]{0,40}628')) {
  foreach ($f in 'README.md', 'README.en.md') {
    if ($texts[$f] -and $texts[$f] -notmatch $pat) { Fail "${f}: contagem de testes ausente: $pat" }
  }
}

if ($failures.Count -eq 0) {
  Write-Output ("OK: {0} documentos verificados, sem falhas." -f $texts.Count)
  exit 0
}
$failures | ForEach-Object { Write-Output "FALHA: $_" }
Write-Output ("{0} falha(s)." -f $failures.Count)
exit 1