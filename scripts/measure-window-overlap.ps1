[CmdletBinding()]
param([Parameter(Mandatory)][string]$Log)

$ErrorActionPreference = 'Stop'
$entry = Select-String -LiteralPath $Log -SimpleMatch 'window spans ' | Select-Object -Last 1
if (!$entry) { throw "Amostra de janelas ausente em $Log" }
$payload = ($entry.Line -split 'window spans ', 2)[1].Trim()
$fields = ($payload -split '\s+', 2)[0]
$windows = @(
    foreach ($field in ($fields.TrimEnd(',') -split ',')) {
        if (!$field) { continue }
        $startHex, $bytesHex, $kind = $field -split ':'
        $start = [Convert]::ToUInt64($startHex, 16)
        $bytes = [Convert]::ToUInt64($bytesHex, 16)
        [pscustomobject]@{ Start = $start; End = $start + $bytes; Bytes = $bytes; Kind = [int]$kind }
    }
)
if (!$windows.Count) { throw 'Amostra de janelas vazia' }

$total = $covered = $coveredUntil = 0L
$sameCount = $sameBytes = $otherCount = $otherBytes = $eligible = 0L
$sameEnd = $priorEnd = 0L
$base = $null
# Order by start, then put the longest window at that start first.
$sorted = $windows | Sort-Object Start, @{ Expression = 'End'; Descending = $true }
foreach ($span in $sorted) {
    $total += $span.Bytes
    if ($span.End -gt $coveredUntil) {
        $covered += $span.End - [math]::Max($span.Start, $coveredUntil)
        $coveredUntil = $span.End
    }
    if ($base -ne $span.Start) {
        $priorEnd = [math]::Max($priorEnd, $sameEnd)
        $sameEnd = 0L
        $base = $span.Start
    }
    # A root can supply a copy but cannot be removed in this estimate.
    if ($span.Kind -eq 1) {
        $eligible++
        if ($sameEnd -ge $span.End) {
            $sameCount++
            $sameBytes += $span.Bytes
        } elseif ($priorEnd -ge $span.End) {
            $otherCount++
            $otherBytes += $span.Bytes
        }
    }
    if ($span.Kind -band 1) { $sameEnd = [math]::Max($sameEnd, $span.End) }
}

[pscustomobject]@{
    windows = $windows.Count
    totalMiB = [math]::Round($total / 1MB, 2)
    coveredMiB = [math]::Round($covered / 1MB, 2)
    overlapMiB = [math]::Round(($total - $covered) / 1MB, 2)
    eligibleWindows = $eligible
    sameBaseCandidates = $sameCount
    sameBaseMiB = [math]::Round($sameBytes / 1MB, 2)
    additionalDifferentBaseCandidates = $otherCount
    additionalDifferentBaseMiB = [math]::Round($otherBytes / 1MB, 2)
}
