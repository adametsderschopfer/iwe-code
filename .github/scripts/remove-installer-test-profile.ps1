# Delete only the temporary data directory created by the Windows installer test.
param([Parameter(Mandatory)][string]$Path)

$maxAttempts = 10
for ($attempt = 1; $attempt -le $maxAttempts; $attempt++) {
    if (-not (Test-Path -LiteralPath $Path -ErrorAction Stop)) { return }
    try {
        Remove-Item -LiteralPath $Path -Recurse -Force -ErrorAction Stop
    } catch [System.IO.IOException] {
        # Windows can report ERROR_DIR_NOT_EMPTY while a child deletion is still pending.
        if ($_.Exception.HResult -ne [int]0x80070091) { throw }
        if ($attempt -eq $maxAttempts) {
            Write-Warning "Could not remove test profile after $attempt attempts: $Path"
            Get-ChildItem -LiteralPath $Path -Recurse -Force -ErrorAction Continue |
                Select-Object -First 20 -ExpandProperty FullName |
                ForEach-Object { Write-Warning "Remaining profile entry: $_" }
            throw
        }
        Start-Sleep -Milliseconds 200
        continue
    }
    if (Test-Path -LiteralPath $Path -ErrorAction Stop) { throw "Test profile still exists after removal: $Path" }
    return
}
