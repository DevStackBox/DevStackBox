param([switch]$Stage, [switch]$CheckOnly)
$ErrorActionPreference = 'Stop'
# Use Windows PowerShell inbox modules even when launched from a PowerShell 7 build.
$env:PSModulePath = Join-Path $PSHOME 'Modules'
$sha = '7ACA0477C32519E54D888102ECF02495C8C05F83D61858A73BF75958DDC29835'
$url = "https://download.visualstudio.microsoft.com/download/pr/c5d455ba-0384-409f-a5c4-c8faba4b0205/$sha/VC_redist.x64.exe"
function Test-Runtime {
    $base = [Microsoft.Win32.RegistryKey]::OpenBaseKey('LocalMachine','Registry64')
    $key = $base.OpenSubKey('SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64')
    try {
        if (!$key -or $key.GetValue('Installed') -ne 1) { return $false }
        $version = [version]'0.0'
        if (![version]::TryParse(([string]$key.GetValue('Version')).TrimStart('v'), [ref]$version) -or $version -lt [version]'14.52.37025.0') { return $false }
        $system = if ([Environment]::Is64BitProcess) { "$env:windir\System32" } else { "$env:windir\Sysnative" }
        foreach ($dll in 'vcruntime140.dll','vcruntime140_1.dll','msvcp140.dll') {
            if (!(Test-Path -LiteralPath "$system\$dll" -PathType Leaf)) { return $false }
        }
        return $true
    } finally {
        if ($key) { $key.Close() }
        $base.Close()
    }
}
if ($Stage) {
    $dir = Join-Path $PSScriptRoot '../../packaging/vc-runtime'
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    $file = Join-Path $dir 'VC_redist.x64.exe'
    if (!(Test-Path -LiteralPath $file)) {
        $download = "$file.$([guid]::NewGuid()).tmp"
        try {
            Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $download -TimeoutSec 180
            if ((Get-FileHash -LiteralPath $download).Hash -ne $sha) { throw 'Unexpected VC++ download digest' }
            Move-Item -LiteralPath $download -Destination $file
        } finally {
            if (Test-Path -LiteralPath $download) { Remove-Item -LiteralPath $download }
        }
    }
} else {
    if (Test-Runtime) { Write-Output 'Compatible x64 VC++ runtime already present.'; exit 0 }
    if ($CheckOnly) { exit 2 }
    $file = Join-Path $PSScriptRoot 'VC_redist.x64.exe'
}
if ((Get-FileHash -LiteralPath $file).Hash -ne $sha) { throw 'Invalid VC++ installer digest' }
if ($Stage) {
    $signature = Get-AuthenticodeSignature -LiteralPath $file
    if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch '^CN=Microsoft Corporation,') { throw 'Invalid Microsoft signature' }
    Write-Output 'Verified Microsoft Visual C++ x64 runtime 14.52.37025.'
    exit 0
}
$p = Start-Process -FilePath $file -ArgumentList '/install /quiet /norestart' -WindowStyle Hidden -Wait -PassThru
Write-Output "Microsoft Visual C++ runtime installer returned $($p.ExitCode)"
if ($p.ExitCode -in 3010,1641) { exit 3010 }
if ($p.ExitCode -notin 0,1638 -or !(Test-Runtime)) { exit 1 }
exit 0
