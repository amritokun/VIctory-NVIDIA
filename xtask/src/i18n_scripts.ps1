$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)

# Inspect expressions without running the scripts or evaluating any values.
function Get-DisplayLiteral($node) {
    $text = $null
    if ($node -is [System.Management.Automation.Language.StringConstantExpressionAst]) {
        $text = $node.Value
    } elseif ($node -is [System.Management.Automation.Language.ExpandableStringExpressionAst]) {
        $text = $node.Extent.Text
        foreach ($part in ($node.NestedExpressions | Sort-Object { $_.Extent.StartOffset } -Descending)) {
            $offset = $part.Extent.StartOffset - $node.Extent.StartOffset
            $text = $text.Remove($offset, $part.Extent.EndOffset - $part.Extent.StartOffset)
        }
    } elseif ($node -is [System.Management.Automation.Language.ParenExpressionAst]) {
        Get-DisplayLiteral $node.Pipeline
    } elseif ($node -is [System.Management.Automation.Language.PipelineAst]) {
        if ($node.PipelineElements.Count -eq 1) { Get-DisplayLiteral $node.PipelineElements[0] }
    } elseif ($node -is [System.Management.Automation.Language.CommandExpressionAst]) {
        Get-DisplayLiteral $node.Expression
    } elseif ($node -is [System.Management.Automation.Language.BinaryExpressionAst]) {
        if ($node.Operator -in 'Format', 'Plus') { Get-DisplayLiteral $node.Left }
        if ($node.Operator -eq 'Plus') { Get-DisplayLiteral $node.Right }
    }
    if (($text -replace '\{[^{}]*\}|`[0abefnrtv]', '') -match '\p{L}') { $node }
}

function Get-DisplayArgument($elements, $skip) {
    for ($i = 1; $i -lt $elements.Count; $i++) {
        $element = $elements[$i]
        if ($element -is [System.Management.Automation.Language.CommandParameterAst]) {
            if ($element.ParameterName -in 'Object', 'Message', 'Prompt', 'InputObject', 'MessageData') {
                if ($null -ne $element.Argument) { return $element.Argument }
                return $elements[$i + 1]
            }
            if ($null -eq $element.Argument -and $element.ParameterName -in
                'ForegroundColor', 'BackgroundColor', 'Separator', 'ErrorAction',
                'WarningAction', 'InformationAction', 'Category', 'ErrorId', 'Tags') {
                $i++
            }
        } elseif ($skip -gt 0) {
            $skip--
        } else {
            return $element
        }
    }
}

$commands = @('Write-Host', 'Write-Output', 'Write-Warning', 'Write-Error', 'Write-Information',
              'Write-Verbose', 'Write-Debug', 'Read-Host', 'Write-Line', 'Write-Text', 'echo')
$root = (Get-Location).Path
$issues = New-Object 'System.Collections.Generic.List[object]'
$files = @(Get-ChildItem -Filter '*.ps1' -File) + @(Get-ChildItem scripts, tools -Recurse -Filter '*.ps1' -File)
foreach ($file in $files) {
    $path = $file.FullName.Substring($root.Length + 1).Replace('\', '/')
    if ($path -match '(^|/)tests/|\.Tests\.ps1$') { continue }
    $tokens = $null
    $errors = $null
    $text = [IO.File]::ReadAllText($file.FullName)
    $tree = [System.Management.Automation.Language.Parser]::ParseInput($text, $path, [ref]$tokens, [ref]$errors)
    if ($errors) { throw "${path}: $($errors -join ', ')" }
    foreach ($node in $tree.FindAll({
        param($candidate)
        $candidate -is [System.Management.Automation.Language.CommandAst] -or
        $candidate -is [System.Management.Automation.Language.ThrowStatementAst] -or
        $candidate -is [System.Management.Automation.Language.AssignmentStatementAst] -or
        $candidate -is [System.Management.Automation.Language.InvokeMemberExpressionAst]
    }, $true)) {
        $sink = $null
        $values = @()
        if ($node -is [System.Management.Automation.Language.CommandAst]) {
            $sink = $node.GetCommandName()
            if ($sink -notin $commands) { continue }
            $skip = [int]($sink -in 'Write-Line', 'Write-Text')
            $values = @(Get-DisplayArgument $node.CommandElements $skip)
        } elseif ($node -is [System.Management.Automation.Language.ThrowStatementAst]) {
            $sink = 'throw'
            $values = @($node.Pipeline)
        } elseif ($node -is [System.Management.Automation.Language.AssignmentStatementAst] -and
                  $node.Left -is [System.Management.Automation.Language.MemberExpressionAst] -and
                  $node.Left.Member.Value -eq 'Text') {
            $sink = '.Text'
            $values = @($node.Right)
        } elseif ($node -is [System.Management.Automation.Language.InvokeMemberExpressionAst] -and
                  $node.Expression -is [System.Management.Automation.Language.TypeExpressionAst]) {
            $type = $node.Expression.TypeName.FullName
            if ($type -like '*MessageBox' -and $node.Member.Value -eq 'Show') {
                $sink = 'MessageBox.Show'
                $skip = [int]($node.Arguments[0].Extent.Text -in '$form', '$owner', '$window')
                $values = $node.Arguments | Select-Object -Skip $skip -First 2
            } elseif ($type -in 'Console', 'System.Console' -and $node.Member.Value -in 'Write', 'WriteLine') {
                $sink = "Console.$($node.Member.Value)"
                $values = $node.Arguments
            }
        }
        foreach ($value in $values) {
            foreach ($literal in (Get-DisplayLiteral $value)) {
                $issues.Add(@($path, $literal.Extent.StartLineNumber, $sink, $literal.Extent.Text))
            }
        }
    }
}
ConvertTo-Json -InputObject @($issues.ToArray()) -Compress
