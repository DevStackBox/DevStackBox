$ErrorActionPreference = 'Stop'
$helper = Join-Path $PSScriptRoot '..\src-tauri\nsis\vc-runtime.ps1'
$ps = "$env:windir\System32\WindowsPowerShell\v1.0\powershell.exe"
& $ps -NoProfile -File $helper -Stage
if ($LASTEXITCODE) { throw 'Staging failed' }
& $ps -NoProfile -File $helper -CheckOnly
if ($LASTEXITCODE -notin 0,2) { throw 'Read-only detection failed' }

# Exercise the release helper in a disposable build tree without running setup.
$root = Join-Path ([IO.Path]::GetTempPath()) ("dsb-vc-" + [guid]::NewGuid())
$dir = Join-Path $root 'src-tauri\nsis'
$stage = Join-Path $root 'packaging\vc-runtime'
try {
    New-Item -ItemType Directory -Path $dir,$stage -Force | Out-Null
    Copy-Item -LiteralPath $helper -Destination $dir
    Set-Content -LiteralPath "$stage\VC_redist.x64.exe" -Value 'invalid fixture'
    $ErrorActionPreference = 'Continue'
    $log = & $ps -NoProfile -File "$dir\vc-runtime.ps1" -Stage 2>&1
    $ErrorActionPreference = 'Stop'
    if ($LASTEXITCODE -eq 0 -or "$log" -notmatch 'Invalid VC\+\+ installer digest') {
        throw "Unexpected digest check result $log"
    }
    Write-Output 'PASS corrupt runtime rejected'
} finally {
    foreach ($file in "$dir\vc-runtime.ps1","$stage\VC_redist.x64.exe") {
        if (Test-Path -LiteralPath $file) { Remove-Item -LiteralPath $file }
    }
    foreach ($folder in $dir,$stage,"$root\src-tauri","$root\packaging",$root) {
        if (Test-Path -LiteralPath $folder) { [IO.Directory]::Delete($folder) }
    }
}
exit 0
