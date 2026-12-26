# Prepare a clean Windows vendor tree without modifying installed data.
param(
  [string]$ZipPath,
  [string]$RepoRoot = (Split-Path -Parent $PSScriptRoot),
  [string]$Version,
  [switch]$CheckOnly
)
$ErrorActionPreference = "Stop"
$policy = Get-Content -LiteralPath (Join-Path $PSScriptRoot '../config/runtime-policy.json') -Raw | ConvertFrom-Json
if (!$Version) { $Version = $policy.runtimeCandidates.mysql }
if ($Version -ne $policy.runtimeCandidates.mysql -or $Version -ne '8.4.13.1') { throw 'Unreviewed MySQL release' }
$expected = 'b96b13299bd0e74deaf543ae77d7aea5dac57bfae24ae30902d8899912a43382'
$RepoRoot = (Resolve-Path -LiteralPath $RepoRoot).Path
$target = Join-Path $RepoRoot 'mysql'
$zipName = "mysql-$Version-winx64.zip"
$stage = Join-Path $RepoRoot ("review-artifacts/mysql-refresh-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $stage -Force | Out-Null
$source = Join-Path $stage $zipName
if ($ZipPath) {
  Copy-Item -LiteralPath $ZipPath -Destination $source
} else {
  curl.exe -fsS --max-time 300 --max-filesize 1073741824 -o $source "https://cdn.mysql.com/Downloads/MySQL-8.4/$zipName"
  if ($LASTEXITCODE) { throw 'MySQL download failed' }
}
if ((Get-FileHash -LiteralPath $source -Algorithm SHA256).Hash -ne $expected) { throw 'MySQL checksum mismatch' }
Expand-Archive -LiteralPath $source -DestinationPath $stage
$tree = Join-Path $stage "mysql-$Version-winx64"
foreach ($item in 'LICENSE','bin/mysqladmin.exe','bin/mysqldump.exe','bin/mysql.exe','bin/mysqld.exe') {
  if (!(Test-Path -LiteralPath (Join-Path $tree $item) -PathType Leaf)) { throw "Missing $item" }
}
$actual = & (Join-Path $PSScriptRoot 'verify-mysql-build.ps1') -Tree $tree -Version $Version
Write-Output "Verified $actual in $tree"
if ($CheckOnly) { return }
Get-ChildItem -LiteralPath $tree -Recurse -File -Filter '*.pdb' | ForEach-Object {
  $output = Join-Path "$stage/symbols" $_.FullName.Substring($tree.Length + 1)
  New-Item -ItemType Directory -Force -Path (Split-Path $output) | Out-Null
  Move-Item -LiteralPath $_.FullName -Destination $output
}
$previous = Join-Path $stage 'previous'
if (Test-Path -LiteralPath $target) {
  if (((Get-Item -LiteralPath $target).Attributes -band [IO.FileAttributes]::ReparsePoint) -or (Test-Path -LiteralPath (Join-Path $target 'data'))) { throw 'Refusing linked or populated MySQL data directory' }
  Move-Item -LiteralPath $target -Destination $previous
}
try { Move-Item -LiteralPath $tree -Destination $target }
catch {
  if ((Test-Path -LiteralPath $previous) -and !(Test-Path -LiteralPath $target)) { Move-Item -LiteralPath $previous -Destination $target }
  throw
}
Write-Output "MySQL staged. Refresh evidence and any prior tree retained under $stage"
