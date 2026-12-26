# Test the v0.1.23 installer locally

Build and finalize using the release runbook. Test this exact file in a disposable Windows test environment:

`src-tauri\target\release\bundle\nsis\DevStackBox_0.1.23_x64-setup.exe`

1. Back up projects and databases. Test both a clean installation and an in-place upgrade from v0.1.22; do not uninstall your working environment to simulate an upgrade.
2. Verify the installer checksum and updater signature. Follow your Windows security policy for publisher warnings; do not disable protections.
3. About must show 0.1.23. Start Apache and MySQL; verify localhost and phpMyAdmin.
4. Open a Laravel site served from public/ with .htaccess also in its parent. Verify a real route and static asset on HTTP and HTTPS. Confirm private parent files are inaccessible.
5. Verify the timestamped Apache configuration backup, custom ports/settings and saved projects. Restart again and check no duplicate baseline appears.
6. Check a plain PHP site, a root-level rewrite site and a pinned PHP runtime. Confirm the PHP terminal still uses global PHP.
7. Check the log viewer's path and fresh error entries. Test the updater from the previous installed release after publication.

8. Open the Start menu shortcut repeatedly with the window visible, hidden and minimized. Verify one tray icon. Confirm the shutdown prompt refuses an active transaction, then commit it and verify the rows after a graceful stop and restart.
9. Verify Composer validation on a test project, the PHP launcher in a new shell and no Local MCP tab or relay. Check Apache and PHP temp-file creation with a temporary probe and remove the probe.
10. Snapshot a disposable v0.1.22 system with a custom www site, external project, customized PHP settings and a database with known rows. Verify the recovery backup on a second disposable profile before interrupting setup. Test a locked file, then interrupt setup during replacement on a separate snapshot. Verify safe refusal or recoverability, successful retry and no import replay. Compare file hashes and database contents.
11. Restore the pre-upgrade snapshot for rollback. Never start an older MySQL against the only copy of an upgraded data directory. Verify the old version starts and its original data matches.
12. Uninstall in the disposable system with retention selected. Verify user data and unrelated PATH entries survive and program shortcuts and registrations are removed. Test explicit data removal only on a separate disposable copy. Repeat installation and launch under a second Windows account.

Run the installed checker against the test installation:

```powershell
.\scripts\test-installed.ps1 -InstallRoot C:\devstackbox -State Running -ReportPath v0.1.23-installed-report.json
```

Record evidence in [the release validation history](../RELEASE-VALIDATION.md).
