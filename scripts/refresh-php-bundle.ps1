param([ValidateSet('8.2','8.3','8.4','8.5')][string]$Branch = '8.3', [switch]$CheckOnly)
$ErrorActionPreference = 'Stop'
$root = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
$phpRoot = Join-Path $root 'php'
$target = [IO.Path]::GetFullPath((Join-Path $phpRoot $Branch))
$policy = Get-Content -Raw -LiteralPath (Join-Path $root 'config/runtime-policy.json') | ConvertFrom-Json
$rule = @($policy.phpBranches | Where-Object { $_.branch -eq $Branch })
if ($policy.schemaVersion -ne 1 -or $policy.platform -ne 'windows-x64' -or $rule.Count -ne 1) { throw 'Invalid runtime policy.' }
$rule = $rule[0]
$releaseBaseUrl = 'https://downloads.php.net/~windows/releases/'

function Get-ReleaseBase([string]$release) {
    if ($release -match '^(\d+\.\d+\.\d+)(?:-(\d+))?$') { return $Matches[1] }
    return $null
}

function Test-RuntimeMatchesRelease([string]$runtime, [string]$release) {
    $runtimeBase = Get-ReleaseBase $runtime
    $releaseBase = Get-ReleaseBase $release
    if (-not $runtimeBase -or -not $releaseBase -or $runtimeBase -ne $releaseBase) { return $false }
    if ($runtime -match '-(\d+)$') { return $runtime -eq $release }
    return $true
}

function Test-MeetsMinimum([string]$branch, [string]$release) {
    $base = Get-ReleaseBase $release
    if (-not $base) { return $false }
    return [version]$base -ge [version]$rule.securityMinimum
}

$releases = Invoke-RestMethod ($releaseBaseUrl + 'releases.json') -MaximumRedirection 0 -TimeoutSec 20
$release = $releases.$Branch
$version = [string]$release.version
$branchPattern = '^' + [regex]::Escape($Branch) + '\.\d+(?:-\d+)?$'
if ($version -notmatch $branchPattern -or -not (Test-MeetsMinimum $Branch $version)) {
    throw 'The release feed does not contain a patched version.'
}
$toolset = $rule.toolset
$zip = $release."ts-$toolset-x64".zip
if ($zip.path -cne "php-$version-Win32-$toolset-x64.zip" -or $version -cne $rule.candidate -or
    $zip.sha256 -notmatch '^[a-fA-F0-9]{64}$' -or $zip.sha256 -ne $rule.sha256) {
    throw 'The Windows release does not match the reviewed candidate. Verify the policy before replacing PHP.'
}
if ($CheckOnly) { Write-Output "Verified metadata for $($zip.path)"; return }
$stage = Join-Path $phpRoot ('.refresh-' + [guid]::NewGuid())
$backup = Join-Path $phpRoot ('.previous-' + $Branch + '-' + [guid]::NewGuid())
$archive = Join-Path $env:TEMP ('devstackbox-php-' + [guid]::NewGuid() + '.zip')
function Assert-OwnedPath([string]$candidate) {
    if (-not [IO.Path]::GetFullPath($candidate).StartsWith($phpRoot + '\', [StringComparison]::OrdinalIgnoreCase)) { throw "Unsafe PHP path: $candidate" }
    if ((Test-Path -LiteralPath $candidate) -and (Get-Item -LiteralPath $candidate).Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)) { throw "Refusing a reparse point: $candidate" }
}
function Assert-Idle {
    $running = Get-CimInstance Win32_Process | Where-Object {
        $_.ExecutablePath -and ($_.ExecutablePath.StartsWith($target + '\', [StringComparison]::OrdinalIgnoreCase) -or $_.ExecutablePath -eq (Join-Path $root 'apache\bin\httpd.exe'))
    }
    if ($running) { throw 'Stop DevStackBox Apache and PHP processes before refreshing the runtime.' }
}
Assert-OwnedPath $target
Assert-OwnedPath $stage
Assert-OwnedPath $backup
Assert-Idle
try {
    Invoke-WebRequest ($releaseBaseUrl + $zip.path) -MaximumRedirection 0 -TimeoutSec 180 -OutFile $archive -UseBasicParsing
    $archiveHash = (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash
    if ($archiveHash -ne $zip.sha256) { throw 'PHP archive checksum mismatch.' }
    Expand-Archive -LiteralPath $archive -DestinationPath $stage
    $phpExe = Join-Path $stage 'php.exe'
    $actual = & $phpExe -n -r 'echo PHP_VERSION;'
    if ($LASTEXITCODE -ne 0 -or -not (Test-RuntimeMatchesRelease $actual $version) -or -not (Test-Path (Join-Path $stage 'php-cgi.exe'))) {
        throw 'PHP runtime validation failed.'
    }
    $exeHash = (Get-FileHash -LiteralPath $phpExe -Algorithm SHA256).Hash.ToLowerInvariant()
    $receipt = @{
        release = $version
        archiveSha256 = $zip.sha256.ToLowerInvariant()
        exeSha256 = $exeHash
    } | ConvertTo-Json -Compress
    [IO.File]::WriteAllText((Join-Path $stage '.devstackbox-release.json'), $receipt)
    $oldIni = Join-Path $target 'php.ini'
    if (Test-Path -LiteralPath $oldIni) { Copy-Item -LiteralPath $oldIni -Destination (Join-Path $stage 'php.ini') }
    else { Copy-Item -LiteralPath (Join-Path $stage 'php.ini-production') -Destination (Join-Path $stage 'php.ini') }
    Assert-Idle
    if (Test-Path -LiteralPath $target) { Move-Item -LiteralPath $target -Destination $backup }
    try { Move-Item -LiteralPath $stage -Destination $target }
    catch {
        if (Test-Path -LiteralPath $backup) { Move-Item -LiteralPath $backup -Destination $target }
        throw
    }
    if (Test-Path -LiteralPath $backup) { Assert-OwnedPath $backup; Remove-Item -LiteralPath $backup -Recurse -Force }
    Write-Host "Verified and installed PHP $version in php/$Branch (PHP_VERSION $actual, archive SHA-256 $($zip.sha256))."
} finally {
    if (Test-Path -LiteralPath $stage) { Assert-OwnedPath $stage; Remove-Item -LiteralPath $stage -Recurse -Force }
    if (Test-Path -LiteralPath $archive) { Remove-Item -LiteralPath $archive -Force }
}
