param([Parameter(Mandatory = $true)][string]$InstallDir)
$ErrorActionPreference = 'Stop'

try {
    $installRoot = [IO.Path]::GetFullPath($InstallDir).TrimEnd('\')
    if ($installRoot -eq [IO.Path]::GetPathRoot($installRoot).TrimEnd('\')) { throw 'Refusing a drive root as the installation directory.' }
    $prefix = $installRoot + '\'
    function Get-OwnedProcesses {
        $processes = @(Get-CimInstance Win32_Process -ErrorAction Stop)
        foreach ($item in $processes) {
            if (!$item.ExecutablePath) {
                if ($item.Name -in @('devstackbox.exe', 'httpd.exe', 'mysqld.exe', 'php.exe', 'php-cgi.exe')) {
                    # A process can exit while CIM enumerates it. Only a live,
                    # still-uninspectable process is an ownership error.
                    $live = Get-CimInstance Win32_Process -Filter "ProcessId=$($item.ProcessId)" -ErrorAction Stop
                    if (!$live) { continue }
                    if (!$live.ExecutablePath) { throw "Cannot verify the executable path of $($item.Name) (PID $($item.ProcessId)). Run setup as administrator." }
                    $item = $live
                } else {
                    continue
                }
            }
            if ($item.ExecutablePath.StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase) -and
                $item.Name -in @('devstackbox.exe', 'httpd.exe', 'mysqld.exe', 'php.exe', 'php-cgi.exe')) { $item }
        }
    }

    $owned = @(Get-OwnedProcesses)
    if ($owned.Count) {
        throw 'Close PHP terminals and use Stop services and quit in DevStackBox before retrying setup.'
    }

    # A process outside this installation can still hold one of its DLLs open.
    # Check only shipped program locations, never project/database contents.
    $files = @()
    if (Test-Path -LiteralPath $installRoot) {
        $files += @(Get-ChildItem -LiteralPath $installRoot -File | Where-Object { $_.Extension -in @('.exe', '.dll') -and $_.Name -notlike '*setup*' -and $_.Name -ne 'uninstall.exe' })
        foreach ($folder in @('apache', 'mysql', 'php', 'phpmyadmin', 'tools')) {
            $path = Join-Path $installRoot $folder
            if (Test-Path -LiteralPath $path) { $files += @(Get-ChildItem -LiteralPath $path -Recurse -File | Where-Object { $_.Extension -in @('.exe', '.dll') }) }
        }
    }
    foreach ($file in $files) {
        try {
            $stream = [IO.File]::Open($file.FullName, [IO.FileMode]::Open, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
            $stream.Dispose()
        } catch { throw "Cannot replace $($file.FullName). Close the program using it and retry. $($_.Exception.Message)" }
    }
    Write-Output 'Verified: DevStackBox services stopped and program files are replaceable.'
    exit 0
} catch {
    Write-Output "Setup stopped before changing application files: $($_.Exception.Message)"
    exit 1
}
