param([Parameter(Mandatory)][string]$Tree, [Parameter(Mandatory)][string]$Version, [switch]$ReportOnly)
$ErrorActionPreference = 'Stop'
if ($Version -notmatch '^8\.4\.\d+\.\d+$') { throw 'Expected a four-part MySQL package release' }
$versions = foreach ($file in 'mysql.exe','mysqladmin.exe','mysqld.exe','mysqldump.exe') {
    (Get-Item -LiteralPath (Join-Path $Tree "bin/$file")).VersionInfo.ProductVersion
}
$builds = @($versions | Sort-Object -Unique)
$actual = & (Join-Path $Tree 'bin/mysqld.exe') --no-defaults --version
if ($LASTEXITCODE -or $actual -notmatch 'Ver (8\.4\.\d+) for Win64') { throw 'Unexpected MySQL server version' }
# Oracle reports the three-part engine version separately from its Windows package revision.
if ($builds.Count -ne 1 -or !$builds[0].StartsWith($Matches[1] + '.')) { throw 'MySQL engine and Windows tool versions disagree' }
if (!$ReportOnly -and $builds[0] -ne $Version) { throw "Expected MySQL $Version, found $($builds[0])" }
$builds[0]
