# Simulate the Windows directory deletion race and exercise the actual cleanup script.
$ErrorActionPreference = 'Stop'
$cleanup = Join-Path $PSScriptRoot '../remove-installer-test-profile.ps1'
$root = [System.IO.Directory]::CreateTempSubdirectory().FullName
$profilePath = Join-Path $root 'install-test-data'
$deletion = @{ Attempts = 0; Failures = 2; Code = [int]0x80070091 }

function Remove-Item {
    [CmdletBinding()]
    param([string]$LiteralPath, [switch]$Recurse, [switch]$Force)
    $deletion.Attempts++
    if ($deletion.Attempts -le $deletion.Failures) {
        throw [System.IO.IOException]::new('Simulated deletion failure', $deletion.Code)
    }
    Microsoft.PowerShell.Management\Remove-Item @PSBoundParameters
}

try {
    $null = New-Item -ItemType Directory -Path $profilePath
    Set-Content -LiteralPath (Join-Path $profilePath 'state.json') -Value '{}'
    & $cleanup -Path $profilePath
    if ($deletion.Attempts -ne 3 -or (Test-Path -LiteralPath $profilePath)) {
        throw 'Temporary profile cleanup did not recover from a pending child deletion.'
    }
    & $cleanup -Path $profilePath
    if ($deletion.Attempts -ne 3) { throw 'Missing profile triggered a new deletion.' }

    $null = New-Item -ItemType Directory -Path $profilePath
    $leftover = Join-Path $profilePath 'remaining.json'
    Set-Content -LiteralPath $leftover -Value '{}'
    foreach ($case in @(
        @{ Code = [int]0x80070091; Attempts = 10 },
        @{ Code = [int]0x80070020; Attempts = 1 }
    )) {
        $deletion.Attempts = 0
        $deletion.Failures = 100
        $deletion.Code = $case.Code
        $messages = [System.Collections.Generic.List[string]]::new()
        try {
            & $cleanup -Path $profilePath 3>&1 | ForEach-Object { $messages.Add("$($_)") }
            throw 'Cleanup hid a persistent deletion error.'
        } catch [System.IO.IOException] {
            if ($_.Exception.HResult -ne $case.Code -or $deletion.Attempts -ne $case.Attempts) {
                throw 'Cleanup retried the wrong error or ignored its retry limit.'
            }
            if (($case.Attempts -gt 1) -ne $messages.Contains("Remaining profile entry: $leftover")) {
                throw 'Cleanup did not report the remaining files after exhausting its retries.'
            }
        }
    }
} finally {
    Microsoft.PowerShell.Management\Remove-Item -LiteralPath $root -Recurse -Force
}
