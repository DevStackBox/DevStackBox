# Release validation history

## v0.1.23 local phpMyAdmin security revision • 27 December 2026

**Approved for publication with documented limitations.** This installer supersedes the 26 December candidate. Its VM results cannot be inherited from that build.

- Installer SHA-256 `FEE2883006C22B7DA4603861DF83B9AFDA896A7DE94763E1B4CF991FB967D3CE`
- Extracted desktop SHA-256 `AC2D52F474E2880C13A62A5444D1454EB3D79F261600DC9BDD224373A07436FD`
- Windows x64 host. Ran `npm run build:release`, `npm run finalize-release` and `node scripts/verify-updater-artifact.mjs release/0.1.23-composer-mcp/DevStackBox_0.1.23_x64-setup.exe`. Updater signatures passed. Windows Authenticode remains unsigned. Finalization now refreshes the adjacent checksum after checking that the installer matches the release metadata.
- Extracted with 7-Zip and compared all 4,880 declared resources byte for byte against a clean staging tree. Earlier smoke traffic had generated cache files in the staging directory. The repeatable web test now works on a temporary copy.
- `npm run check:ci` passed 107 frontend tests, TypeScript and documentation coverage. `cargo test --locked --offline --manifest-path src-tauri/Cargo.toml --lib` passed 106 with two integrations excluded by design. `npm run test:packaging` passed nine.
- Created a qualification.marker in the extracted test copy. Ran `./scripts/test-database-workspace.ps1 -CandidateTree review-artifacts/vm23/fix-payload/mysql` with and without `-SqlZip review-artifacts/vm23/main-test.zip`. Both excluded integration tests passed on disposable profiles. `npm run test:php-cli` passed one. The five suites total 225 passing cases.

### phpMyAdmin 5.2.3 local changes

These are downstream changes. The upstream version remains 5.2.3. Review each change before replacing the vendor tree. The release check pins normalized source hashes in `scripts/phpmyadmin-security.json`. Never regenerate them solely to make a build pass.

| Advisory | Change and evidence |
| --- | --- |
| CVE-2026-119426 | Common rejects invalid POST tokens before reading the parsed SQL body. The isolated HTTP test observed 403 for normal and AJAX requests without a token and accepted a valid cookie login. |
| CVE-2026-119427 and CVE-2026-119562 | Designer settings and central column properties use MySQL hex literals on insert and update. With configuration storage enabled on isolated MySQL, verified inserts and updates for both through HTTP and checked stored values independently. |
| CVE-2026-119429 | The generic preference controller accepts only NavigationWidth and single-level Console preferences. PHP pattern tests cover allowed and rejected keys. Verified the two-factor setup form loads and allowed console and navigation preferences save while unrelated keys are refused. No authenticator was enrolled. |
| CVE-2026-119563 | Designer history encodes table names as text in source and distributed JavaScript. Both files passed source checks. A JSDOM test ran the distributed renderer with packaged jQuery and confirmed the table label stays text without child markup. This was not a visual check of the full Designer. |
| CVE-2026-119428 and CVE-2026-119561 | No setup directory in the staged package. Setup checks for a leftover validator before upgrading. The package includes the pinned WebAuthn validator. The compiled guard and the actual installer on the VM both refused a legacy validator and preserved it. |

Run `python scripts/qualify-phpmyadmin.py review-artifacts/vm23/fix-payload` on the extracted tree. Verified loopback PHP, a disposable MySQL instance, cookie login as a limited account, structure, import and export page loads and graceful shutdown. Uploaded an SQL fixture, verified one inserted row independently through MySQL, then exported the table and found that row in the SQL dump. The first fixture left a MySQL monitor child. Stopped that disposable process, added no-monitor and explicit shutdown, and reran successfully.

### Local MCP

Run `node scripts/qualify-mcp-ui.mjs review-artifacts/vm23/fix-payload/devstackbox.exe review-artifacts/vm23/fix-payload --clients` and repeat with `--interrupt-dump` instead of `--clients`. Codex discovered six tools. Claude Code connected. Scripted permissions, PHP edits, database creation, schema, backup and shutdown passed. The interruption run observed 1,482 bytes in a partial dump before termination. Restart rejected the repeated request, left no completed SQL file, and preserved the 64 MiB source payload. This covers termination during a backup write. Other action types require separate evidence.

Separate guest isolation test. Built `cargo build --locked --offline --manifest-path src-tauri/Cargo.toml --example mcp_qualification` and verified the helper SHA-256 `526C2CCC623E4EF7A5B2DB841540A46335A277F11DAA8BDE61898BFD25F39D74`. An initial script used the reserved PowerShell HOME name and stopped before creating a user. After renaming that variable, a temporary standard account's relay exited with denial. The original owner successfully initialized protocol 2025-06-18 with the same invitation. The helper removed the temporary account and verified its absence. This exercises the shared pipe implementation in a debug test binary. The client tests above used the packaged desktop.

### Windows 11 Enterprise Evaluation guest, 27 December

Used the existing Hyper-V VM without checkpoints. Checked the installer digest before each installation and compared the desktop and seven security files to the extracted installer. Ran PHP syntax checks and checked Apache 2.4.72 and PHP 8.3.38. The guest already had Visual C++ 14.52.37025.0. This run cannot qualify first-time Microsoft runtime installation.

| VM procedure | Result |
| --- | --- |
| Remove the previous build, save its profile separately, verify empty install and profile paths, run the candidate with /S | Passed. PATH registered and a disposable MySQL 8.4.13 instance returned the expected binary value and table status. |
| Uninstall the exact candidate with /S | Passed twice. PATH removed. Site and profile markers and the database file remained. |
| Install v0.1.22, initialize MySQL 8.4.11, run candidate /S /UPDATE and terminate setup once the site moves to _www_preserve | Observed exit -1 and the saved site. Manually restored preserved site and phpMyAdmin configuration before retry. The retry succeeded. No automatic rollback was demonstrated. |
| Repeat v0.1.22 to v0.1.23 without termination | First attempt upgrade-102217790 failed. Subsequent probe saw a desktop hash mismatch. The launcher discarded the numeric exit code. No cause confirmed. Retry upgrade-102257257 succeeded without manual repair. |
| Verify both upgraded profiles and restore the original QA profile | Site and profile markers, phpMyAdmin customization, binary value 00DEADBEEF01 and CHECK TABLE status OK on MySQL 8.4.13. Final verification restoreqa-102404624 passed. |

The installed Composer PHAR reported 2.11.4 under bundled PHP in composer-102849903. In legacy-102854130 the helper placed an inert marker at phpmyadmin/setup/validate.php and started the verified installer with /S /UPDATE. It refused with code 1, leaving the executable digest, site and configuration markers and legacy file unchanged. The helper then moved the fixture outside the web root.

Host regression command `powershell.exe -NoProfile -File scripts/test-nsis-upgrade-stop.ps1` passed legacy setup refusal, locked DLL refusal and retry during install and uninstall, and website preservation. These controlled lock cases do not establish the cause of the first direct-upgrade failure.

### QA8 repeat upgrades

Ran two more v0.1.22 to v0.1.23 upgrades with separate MySQL 8.4.11 data directories and the app closed. Both installers returned zero in each round. Both upgrades passed without retry. Site and profile markers, the phpMyAdmin configuration digest and the binary row survived. The original QA profile was restored and verified on MySQL 8.4.13. The final guest result at 10:38:32 was `DONE QA8 two upgrades, original profile 8.4.13 00DEADBEEF01 dsbqual.t check status OK retried=False`. See guest `C:\DSBQA\results.txt` and local `review-artifacts/vm23/rounds8.ps1` and `phases.log`. The first failure did not recur.

### Extracted payload comparison with bbf5d11

Extracted the main release installer again with 7-Zip and compared the files against Git blobs and LFS object digests and sizes. The local file-level inventory is `review-artifacts/vm23/payload-vs-head.csv`. The comparison used the committed phpMyAdmin exclusion policy and mapped config.inc.php and devstackbox-theme.inc.php to the two tracked templates in config/.

| Component | Shipped | Exact Git bytes | LFS content | Only CRLF/LF differences |
| --- | ---: | ---: | ---: | ---: |
| phpMyAdmin | 3521 | 3519 | 0 | 2 |
| PHP 8.3 | 85 | 13 | 68 | 4 |
| Apache | 999 | 927 | 52 | 20 |
| MySQL | 262 | 148 | 107 | 7 |
| Composer | 2 | 2 | 0 | 0 |

All 795 policy exclusions were absent. No other omissions, extra files or content mismatches occurred in these five components. The compiled desktop and PHP launcher matched the prior VM reference extraction. This comparison does not establish a reproducible build of compiled executables.

### Scope of Windows evidence

Historical `rollback-202006853` verified an older Hyper-V checkpoint after restoration. It provides no evidence of installer rollback. For the current candidate the helper manually recovered preserved files and retried setup. QA8 covered normal upgrades only.

**Accepted known gap for v0.1.23 by publisher decision.** Setup uses per-machine installation and requires elevation. The temporary standard account tested MCP isolation only. Installation initiated by a standard account with separate administrator credentials, followed by first launch and service use under that standard account, remains unqualified. Check which account receives configuration and whether services, projects, PHP and Composer work without running the desktop elevated.

For a replacement artifact without checkpoints, record new installer and desktop hashes, refresh the guest verification inputs and use a disposable profile with the original QA data saved separately. Verify clean app installation and uninstall, then seed v0.1.22 independently for normal and interrupted upgrades. Verify the site, configuration, binary database value and table status after each recovery. Record any manual intervention. Restore and verify the original profile at the end. A reinstall of v0.1.22 with separately saved compatible data is a separate recovery test. Never start older MySQL directly against an upgraded data directory.

### Distribution checks

The publisher confirmed [Microsoft runtime redistribution rights](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist) on 27 December. `powershell.exe -NoProfile -File scripts/test-vc-runtime.ps1` verified Microsoft Visual C++ x64 14.52.37025 and rejected a corrupted copy.

`node scripts/verify-updater-artifact.mjs --metadata release/0.1.23-composer-mcp/DevStackBox_0.1.23_x64-setup.exe release/0.1.23-composer-mcp/latest.json` verified the local checksum, update manifests, WinGet metadata and changelog. A deliberately stale manifest failed validation. The live update feed still served 0.1.22 during qualification.

### Accepted risks and post-publication verification

The original upgrade failure remains unexplained. Capture the installer exit code, running processes and preservation paths on any recurrence. Interrupted setup required assisted recovery. The publisher accepted assisted recovery and deferred Windows Authenticode signing. See the [recovery procedure and v0.1.22 fallback](https://www.devstackbox.com/download#upgrade-recovery). Verify live updater delivery after publication. Any changed installer requires its own qualification. Local evidence is under `review-artifacts/vm23/`.

## v0.1.23 Composer and Local MCP candidate • 26 December 2026

**Approved for publication with documented limitations.** Application source 9b42d93, Windows x64. The later test and documentation edits do not change the packaged app.

- Installer SHA-256 65E1877584639EC48207BD3B90B11707D0B762F3C14EEC40890D39F54ECEAA1D
- Installed desktop SHA-256 09147F4332D06FADC5D7F24620B1622362028B1B6EAA0DF7E727FCF46DD2B428
- npm run build:release, npm run finalize-release and node scripts/verify-updater-artifact.mjs passed. The extracted desktop matched after accounting for the NSIS bundle marker. All 4,880 packaged resources matched. The local Windows updater manifest references the verified signature. The installer lacks Windows Authenticode signing.
- npm run check and npm run check:ci passed. The latter included two additional Composer context cases for 107 frontend tests. Coverage included 33 screens, nine non-route flows and 41 MDX documents. npm run test:packaging passed five and npm run test:php-cli passed one.
- cargo test --locked --offline --manifest-path src-tauri/Cargo.toml --lib passed 106. Ran scripts/test-database-workspace.ps1 twice, once with a synthetic ZIP containing a line-30 CREATE TABLE conflict. Both normally ignored tests passed on disposable MySQL profiles. Total across suites was 221, counting each test once.
- npm audit and cargo-audit reported zero known vulnerabilities. The three Rust maintenance notices for zbus_names, zvariant and zvariant_derive do not occur in the locked Windows x64 normal dependency tree. These scans do not cover all bundled binaries.
- scripts/qualify-php-candidates.py verified CLI, extensions, temporary files, Composer and Apache CGI on 8.2.37, 8.3.38, 8.4.29 and 8.5.14. Only PHP 8.3.38 ships. Composer 2.11.4 Check version and project Validate passed in the packaged UI with a pinned 8.3 profile. A missing pinned INI correctly blocked validation. A minimal INI without the required extensions returned a generic validation failure.
- Installed Laravel 12.78.0 with bundled Composer into a disposable folder. Tested the extracted Apache and PHP over loopback HTTPS with a temporary configuration and private CA. Certificate verification passed, /dsb/health returned 200, tmpfile worked and /.env returned 404. Apache logged session-cache and IP server-name warnings. This does not exercise the Windows trust installation workflow.
- Windows 11 Enterprise Evaluation VM. Uninstalled the earlier build, checked PATH removal and preserved files, installed v0.1.22 and created a separate 8.4.11 database. Ran the candidate with /S /UPDATE. Site, profile, phpMyAdmin customization, PATH and desktop digest passed. MySQL 8.4.13 returned the original binary row and CHECK TABLE OK on both test profiles. See phases.log direct-230513126 and probe-230817535. No VM checkpoints created.
- Installed guest Settings > Local MCP opened and a disposable stdio client initialized and listed six tools. On the extracted package, scripts/qualify-mcp-ui.mjs --clients and --recovery passed including Codex tool discovery, Claude Code connection, scripted grant checks and interrupted folder approval. No model-driven write was requested.
- scripts/qualify-backup.py completed the disposable phase matrix. scripts/qualify-backup-mid-import.py with --desktop verified cancellation and forced termination left partial data without automatic replay on restart. Restoring each recorded recovery archive returned the original state.
- scripts/qualify-shutdown.py on the extracted package initially timed out during tray and dialog automation. Updated the test to wait for the refreshed hidden-window menu and actual dialog controls. Two successive reruns passed transaction refusal, duplicate Quit, Cancel, keep, stop, Apache identity checks, restart and committed byte comparisons. Local evidence is under review-artifacts/vm23/rc-*.log.

### Bundled runtime triage, 26 December 2026

Queried NVD CVE API 2.0 with isVulnerable and exact CPE names for apache:http_server:2.4.72, oracle:mysql:8.4.13, php:php:8.3.38, phpmyadmin:phpmyadmin:5.2.3 and composer:composer:2.11.4. Responses saved locally as vm23/nvd-*.json. Zero matches for Apache, MySQL and Composer cannot rule out missing coverage or affected transitive components. The PHP match CVE-2007-3205 assumes a one-argument parse_str call. Reflection on bundled PHP confirmed two arguments are mandatory.

**Block publication for phpMyAdmin review.** The [upstream stable feed](https://www.phpmyadmin.net/home_page/version.json) returned 5.2.3. NVD matched seven advisories. The extracted installer excludes setup/ (CVE-2026-119428) and contains web-auth/webauthn-lib v3.3.12 (CVE-2026-119561 requires its absence). Recheck old files on upgrades. Five matches require resolution or documented applicability review.

- [CVE-2026-119426](https://nvd.nist.gov/vuln/detail/CVE-2026-119426) concerns cross-site requests. Local-only Apache access alone does not resolve browser-originated risk.
- [CVE-2026-119427](https://nvd.nist.gov/vuln/detail/CVE-2026-119427) and [CVE-2026-119562](https://nvd.nist.gov/vuln/detail/CVE-2026-119562) concern authenticated SQL operations.
- [CVE-2026-119429](https://nvd.nist.gov/vuln/detail/CVE-2026-119429) concerns two-factor settings.
- [CVE-2026-119563](https://nvd.nist.gov/vuln/detail/CVE-2026-119563) concerns stored cross-site scripting.

These are version matches, not confirmed exploitation. Require a reviewed upstream fix or validated mitigation before shipping. Retest upgrade, login, database navigation and import/export on the replacement artifact.

### Remaining qualification

The public updater served v0.1.22 during this run. Direct installer upgrade does not qualify live updater delivery. Exact-hash clean installation, uninstall and interrupted installer recovery still need isolated testing. The previous assisted recovery applies only to the previous hash. No automatic recovery was established. Cross-account isolation and termination during MCP writes remain open. Complete bundled-runtime advisory review and confirm redistribution rights before public release. Do not infer approval from earlier candidate reports.

## v0.1.23 MCP dependency rebuild

Installer SHA-256 C496FD132B65180907C45EDDF232FA148FCDF442521A0D349F0B5FDF995FD576. Earlier installer results below apply only to their original binaries.

- Updater signature verified. Rust tests passed 106 with two ignored, both passed separately.
- RustSec reported zero known vulnerabilities and three maintenance warnings for zvariant, zvariant_derive and zbus_names. The locked Windows x64 normal dependency tree excludes all three.
- Packaged Settings showed a clickable Local MCP tab. Codex discovered six tools and Claude Code connected. Scripted permission and interrupted approval checks passed.
- Hyper-V Windows 11, previous v0.1.23 desktop FCDE8D7B to B51F1E16AB872AE57AFC5E9E911EEB3ED8882E3018705B0938B362ACC06C4160. Baseline 214258293 passed. Forced installer exit after site preservation (214309666). Recovery 214331448 manually restored preserved site and configuration where applicable before rerunning /S /UPDATE. Exit 0, PATH present, Apache 2.4.72 and PHP 8.3.38 launched. Profile, site and phpMyAdmin markers survived. MySQL 8.4.13 returned 00DEADBEEF01 and CHECK TABLE OK. Independent payload probe 214420464 passed.
- In the guest, UI Automation opened Settings > Local MCP and created a temporary connection. The installed helper passed initialize and tools/list with six tools. Disconnected without grants. Local evidence in vm23/phases.log, installed-mcp.png and installed-tools.png.
- This verifies assisted recovery only. Automatic recovery, direct v0.1.22 upgrade on this hash and live updater delivery remain unverified. Hold public distribution.

## v0.1.23 local candidate - 26 December 2026

**Approved for publication with documented limitations.** Tested on Windows x64 with disposable profiles and loopback ports. The installed working environment was left running. No public release, website deployment or signing credential changes.

### Attended MCP installer

- DevStackBox_0.1.23_x64-setup.exe, 133378773 bytes. SHA-256 AF184FF7B12E5CF4D50B9E32BA6161751E5AF81941857C5EF05F413BE98CCA1F. Extracted desktop SHA-256 E3D30789B464785A68907B1A4330546EE37AD2BC4546BCEECFF7EF56A9367E7F.
- npm run build:release, npm run finalize-release and node scripts/verify-updater-artifact.mjs passed. All 4880 extracted resources matched the build inputs. Updater signatures verified. No Windows Authenticode signature.
- npm run check:ci passed 105 tests. cargo test --locked --manifest-path src-tauri/Cargo.toml --lib passed 106. Both ignored database tests passed separately via scripts/test-database-workspace.ps1 with and without -SqlZip. Existing-table error 1050 preserved the existing row.
- python scripts/qualify-mcp-clients.py checked debug discovery. From the candidate worktree ran node scripts/qualify-mcp-ui.mjs ../vm23/mcp-payload/devstackbox.exe ../vm23/mcp-payload --clients. Codex discovered all six tools and Claude Code connected. A scripted client exercised approval, denial, duplicate rejection, disconnect, PHP changes, database creation, schema, backup, service stop and workflow handoff. Logs are in the local vm23 folder. No live model requests.
- Windows 11 Enterprise Evaluation, Hyper-V. The launcher checked the candidate SHA-256 before setup and the installed desktop digest after setup. Clean /S passed without a preinstalled runtime. Setup registered PATH, installed runtime 14.52.37025.0 and returned Apache 2.4.72 and PHP 8.3.38. On a separate checkpoint /S /UPDATE from v0.1.22 preserved the site, profile marker, phpMyAdmin customization and MySQL row 00DEADBEEF01. CHECK TABLE returned OK on 8.4.13. Uninstall /S removed the desktop executable and PATH entry, retaining the site, profile marker and InnoDB table file. See vm23/phases.log fresh-204639783, upgrade-204917804 and uninstall-205103320.
- Each session requires manual pairing. The helper PID does not authenticate an editor. Local approval writes a create-new request ID receipt before execution. Incomplete receipts prevent automatic reuse. Losing the local receipt folder or submitting a different ID defeats deduplication. Test cross-account isolation and forced termination during writes before public distribution.

### Recovery and security follow-up on AF184FF7

Windows x64, isolated local profiles and loopback MySQL. The candidate installer was unchanged by these test-only changes. Local evidence is in the sibling vm23 folder.

- Built the matching test helper with cargo build --locked --release --manifest-path src-tauri/Cargo.toml --example backup_qualification. Ran python scripts/qualify-backup.py in a temporary test tree with the extracted MySQL files, followed by python scripts/qualify-backup-mid-import.py review-artifacts/backup-qualification-1798298867 --desktop with the extracted desktop binary. The helper injected failures and drove restore operations. Desktop restart checks used the actual packaged app.
- All 27 phase checks ran across four backup and five restore phases. Eight rejected archive cases preserved the file and database snapshots. The late cancellation at restoring_www came after the last file was published and completed successfully. Both delayed cancellation and forced termination during SQL import left partial data unchanged through two desktop restarts each. Both recovery ZIPs restored the original file and row. See final-backup.log and final-mid.log.
- cargo test --locked --manifest-path src-tauri/Cargo.toml --lib passed 106 tests with two ignored. Replaced ambiguous missing-manifest fixtures with a valid manifest, exact-limit success and specific errors for one excess entry or byte. This exercises scaled aggregate limits without creating a 32 GiB fixture.
- node scripts/qualify-mcp-ui.mjs ../vm23/mcp-payload/devstackbox.exe --recovery passed. Forced exit after recording approval for project registration, before selecting a folder. Restart rejected the old invitation, required a new grant and refused the incomplete request ID without creating another approval. This is not a mid-write crash test for every action. The --clients run with the same payload also passed after correcting the test helper scope. See final-recovery2.log and final-clients2.log.
- npm audit --json returned zero findings. cargo-audit audit --file src-tauri/Cargo.lock --json returned zero vulnerability entries and 11 warnings using advisory revision bc59f0e1a3b483937cc168f612e1fee83e0216ec. cargo tree --locked --manifest-path src-tauri/Cargo.toml --target x86_64-pc-windows-msvc -e normal --prefix none included five warned packages. Tokio AsyncFd is Unix-specific. A source search across 297 resolved dependency source directories found no apparent anyhow Error::downcast_mut call outside anyhow itself. This is a source check only. Pending review includes anyhow 1.0.103 or newer, the withdrawn pin-project-lite 0.2.17 and unmaintained pin-utils and serial. No dependency changes were made. See final-rust.json, windows-tree.txt, downcasts.txt and final-npm.json.

### Previous installer from 1171586

- The previous installer failed on Windows 11 Enterprise Evaluation without VCRUNTIME140.dll. PHP failed and Apache displayed a loader error. Do not distribute the previous build.
- Rebuilt with npm run build:release and regenerated local metadata with npm run finalize-release. The new installer is 133272569 bytes, SHA-256 053AEF9AC3E6D51C37544B5D351B2AD9E0E81C6DE940483378106D5D3C2FC108. Packaged desktop SHA-256 FCDE8D7BD199552C9289B546EE9C8E70ADA7AB79ABEC0D46D72849D4124FDD6F.
- Verified updater signatures, all 4880 resource files and the extracted Microsoft runtime digest. Windows Authenticode status for DevStackBox remains NotSigned. Confirm Microsoft runtime redistribution rights before publishing.
- Ran powershell.exe -NoProfile -File scripts/test-vc-runtime.ps1 (Microsoft signature and corrupt package rejection), npm run test:packaging (5 passed), node scripts/validate-docs.mjs (41 pages) and powershell.exe -NoProfile -File scripts/test-nsis-upgrade-stop.ps1 (compiled guards passed).
- Restored a clean Hyper-V checkpoint with no installation, user profile data or VCRUNTIME140.dll. Ran setup /S. Verified exit 0, installed desktop digest, machine PATH, runtime 14.52.37025.0, httpd.exe -v (2.4.72) and php.exe -n -r 'echo PHP_VERSION;' (8.3.38). The console paused in selection mode. After resuming, both the original test and repeat probe reported success. Evidence in review-artifacts/vm23/phases.log and fresh-pass.png.

- On a separate checkpoint, installed the Microsoft runtime and v0.1.22, then created a site marker, profile configuration, phpMyAdmin customization and an InnoDB BLOB. Upgraded with /S /UPDATE. Verified the markers, installed executable, machine PATH and runtime. MySQL 8.4.11 before and 8.4.13 after returned 00DEADBEEF01 and CHECK TABLE status OK on port 33976.
- Ran uninstall.exe /S. Verified exit 0, desktop executable and PATH entry removed, site and profile markers intact and the test table file still present. This checks file retention only.
- Restored the v0.1.22 checkpoint. Terminated setup when \_www_preserve contained the site marker. Moved partial files aside, restored the saved www folder and any phpMyAdmin configuration backup, then reran /S /UPDATE. Verified the same files, PHP, Apache, MySQL record and CHECK TABLE. This covers one interruption point with manual recovery. It does not demonstrate unattended rollback.

- Restored the v0.1.22 checkpoint and verified MySQL 8.4.11 and the original test data. Returned to the v0.1.23 upgrade checkpoint and confirmed both services running after using Start all services in the desktop app.

### Superseded candidate identity

- Installer source ce6f654. The helper used the same Rust and embedded configuration sources.
- DevStackBox_0.1.23_x64-setup.exe, 114683078 bytes. SHA-256 4E20C624766809AFF8C023D26F3E6E214542CFB3F514F50DA3953E4CB05F44FD.
- Packaged desktop SHA-256 036345C843DF9036F8C88452BB62947C70D8F64EA235B3AFEFB3BFA92BAC01EF. The only difference from the build executable was the NSIS type marker.
- Backup helper SHA-256 E26834883DFB0D9BA3A62281CEABC313BA926ED88B90940FA78FDEE5F90B62F3.
- npm run build:release and npm run finalize-release passed. Verified both updater signatures and matching local manifests, notes and checksum. Windows Authenticode status was NotSigned.
- Verified the prior v0.1.22 installer with node scripts/verify-updater-artifact.mjs and retained it locally. Extracted both signed installer payloads with 7-Zip. Compared 4880 candidate resources against build inputs, checked absence of PDB files and confirmed only PHP 8.3 is bundled.

### Checks on the superseded build

- npm run check:ci passed 105 tests, TypeScript, 33 screens, nine additional flows and 41 documentation pages. npm run test:packaging passed five tests.
- cargo test --locked --manifest-path src-tauri/Cargo.toml --lib passed 105. Ran both ignored database tests separately using scripts/test-database-workspace.ps1 with and without -SqlZip. Both passed.
- python scripts/qualify-php-candidates.py passed CLI, temporary files, extensions, Composer and Apache CGI for 8.2.37, 8.3.38, 8.4.29 and 8.5.14. Node scripts/test-apache-overrides.mjs passed with and without --legacy. Extracted phpMyAdmin rendered its login page over isolated Apache CGI with HTTP 200. Fresh and preserved v0.1.22 configurations passed login, authenticated reload and logout on private test ports. No cookie-key warning appeared.
- PowerShell scripts/test-php-path.ps1, scripts/test-upgrade-stop.ps1 and scripts/test-nsis-upgrade-stop.ps1 passed. These exercise PATH logic and compiled setup guards, including locked payloads and www preservation.
- Ran scripts/test-tray-window.py and scripts/qualify-shutdown.py against the release build and extracted executable. The final shutdown test initially failed to read the native menu. The isolated rerun waited for a readable label and retried opening a dismissed menu (rc23-final-quit3.log). Repeated launch, tray activation, cancel, keep, stop, transaction refusal and exact committed data after restart passed.
- Initialized a disposable database using the previous payload. Stopped it, copied its closed data directory, opened the original test data with the new MySQL, restarted and checked exact binary values and CHECK TABLE. Reopened the untouched cold copy with the previous MySQL. All checks passed.
- cargo build --locked --release --manifest-path src-tauri/Cargo.toml --example backup_qualification followed by python scripts/qualify-backup.py passed. Eight rejection fixtures preserved file and database snapshots. Nine phases exercised cancellation, forced termination and blocked service stops and Quit. Cancellation at the final website phase completed the restore. This is not a rollback guarantee.
- python scripts/qualify-backup-mid-import.py review-artifacts/backup-qualification-1798289910 --desktop passed delayed cancellation and forced termination. Both left partial data unchanged through repeated restarts. Both recorded recovery ZIPs restored the original file and database.
- Website npm test passed six tests. Lint, production build and HTTP smoke checks passed across 54 routes. The website changes remain local.
- Local evidence is under review-artifacts/rc23-\*.log, rc23-refresh and backup-qualification-1798289910. The initial failed runs are retained. See rc23-final-rust, rc23-final-backup, rc23-final-mid, rc23-final-verify, rc23-final-auth-db and rc23-profile-build logs. The mid-import driver copied the final extracted desktop executable.

### Outstanding release checks

- Complete the [installer checklist](getting-started/local-install-test.md) on the replacement build. Desktop service startup, a second account, real Laravel HTTPS and end-to-end updater acceptance remain open. Repeat application-level tests from the previous build before sign-off. The VM checks used the command-line tools directly.
- npm audit reported zero findings. cargo-audit reported zero vulnerability entries and 11 warnings. A locked Windows normal dependency tree included five flagged crates. Review anyhow and tokio soundness notices, pin-project-lite withdrawal and unmaintained serial and pin-utils before freezing the final build. No direct AsyncFd or downcast_mut call was found in application Rust sources. Transitive exposure remains unverified.
- The former phpMyAdmin shared default is discarded. Managed profiles store a random cookie key outside the web root. Custom keys are preserved. With a custom temporary directory or unavailable storage, phpMyAdmin may display its per-session fallback warning.
- The interrupted upgrade and checkpoint rollback runs used the previous installer. Repeat both with the MCP installer. Attended pairing cannot verify editor identity.

## v0.1.19 qualification - 26 October 2026

- Final installer: `src-tauri/target/release/bundle/nsis/DevStackBox_0.1.19_x64-setup.exe`. SHA-256: `0ACA257FDFDBD60EDEB6A0196D90048EDB1D3CC83E1FFCF6E1F1599CF5A916DC`. Updater signatures verified (`build:release`, `finalize-release`).
- Automated: `pnpm run check` (70 frontend tests); 61 Rust lib tests; `test:packaging`, `test:php-cli`; Apache override regression.
- Includes post-audit fixes: PHP CLI launcher and PATH, Logs archives tabs, false crash probe filtering, PHP default UI states.
- Not repeated in this pass: full in-place upgrade smoke from every prior public version on a maintainer machine.

## v0.1.18 qualification - 25 October 2026

- Final installer: `src-tauri/target/release/bundle/nsis/DevStackBox_0.1.18_x64-setup.exe`, 187491450 bytes. SHA-256: `5A86AF4BC95D6683691A142C86820A9D95D93A2D17057A0EC42A2D18B5559B18`. Updater signatures verified (`build:release`, `finalize-release`).
- Automated: `pnpm run check` (45 frontend tests, 39 docs); 50 Rust lib tests; Apache override regressions (legacy + baseline); `scripts/test-database-workspace.ps1` (`native_workspace_round_trip`).
- Not repeated in this pass: in-place upgrade from installed v0.1.17 on a maintainer profile; live browser visual audit of every database dialog state.

## v0.1.17 post-release verification - 23 October 2026

- GitHub release v0.1.17 is published, with installer, signature and latest.json. `finalize-release --verify-github v0.1.17` passes the asset-digest comparison.
- Installed C:/devstackbox/devstackbox.exe reports ProductVersion 0.1.17. This proves version presence, not the upgrade path or website health.
- Local https://laracorekit-website.test/ could not connect during this check; live Laravel routing is still unverified.
- Live production website smoke passed: 39 pages, headings, canonicals, internal links/anchors, assets, 404, sitemap and search.
- Fresh HTTP checks of the public download and feature-status pages returned 200 with v0.1.17 content; the download page did not show its unavailable-release fallback.
- Local documentation validator and four website tests passed after the post-release wording changes.
- Documentation publication status corrected from source preparation to released; historical validation limitations retained.

## v0.1.17 qualification - 23 October 2026

- Final installer: `src-tauri/target/release/bundle/nsis/DevStackBox_0.1.17_x64-setup.exe`, 187366159 bytes. SHA-256: `3128C4CAAAF8692E52E7A0EE68B7EF0ABF4FFBEC89FD224F505FF8B7AB0910AB`. Both updater signatures verified (`verify-updater-artifact.mjs`, `finalize-release`).
- Isolated Apache regression (`scripts/test-apache-overrides.mjs`): parent `.htaccess` ignored; public rewrites and assets work; private parent fixture inaccessible; paths with spaces covered.
- Automated validation: `pnpm run check` (42 frontend, docs, release inputs); 43 Rust tests; signed NSIS build completed.
- Not repeated in this pass: in-place upgrade from an installed v0.1.16 profile, or live Laravel project HTTP/HTTPS on a maintainer machine. Treat those as post-install checks if needed.
- Release metadata finalized: `latest.json`, WinGet template, changelog SHA, `release/notes-v0.1.17.md`.

v0.1.12 was published on 18 October 2026. Reports below preserve historical candidate evidence; the internal build numbers 0.1.13ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Å“0.1.15 predate that public release and are distinct from the subsequent public v0.1.13 patch.

## v0.1.13 qualification - 19 October 2026

- Final installer: `DevStackBox_0.1.13_x64-setup.exe`, 187160175 bytes. SHA-256: `C278038B57A0F4C7CDDAF7D38709E5DB03F3A05686EFF4D16BF2BCCBF17E1875`. Both updater signatures verified.
- GitHub Windows verification passed for code revision `2eb59ac`; release metadata is finalized separately.

- 27 frontend tests and 33 Rust library tests passed; TypeScript, documentation validation, release input verification and strict Clippy passed.
- The compiled app refused an orphan-host HTTPS update without changing saved/generated configurations or creating a CA.
- Upgrade-stop helper and compiled NSIS harness passed: only owned processes stopped; locked binaries blocked replacement; existing website backups and locked website folders were preserved; retries succeeded after unlocking. These used disposable fixtures, not the installed application.
- Website: 4 tests, ESLint, production build and the 39-page HTTP smoke passed. Website CI now excludes its nested app-source checkout from website linting.
- An independent Node verifier checks both the installer Minisign signature and its trusted comment against the configured updater public key.
- Windows Authenticode signing is pending. This release remains subject to Windows publisher/reputation warnings.
- Not repeated for this patch: clean-machine installer/UI qualification, manual upgrade and installed auto-update. The earlier isolated Apache reproduction was blocked by automatic approval review. Existing Laravel HTTP 500 and stale Apache logs are not claimed fixed.
- Historical reports below apply to their named artifacts, not automatically to v0.1.13.

## Public candidate preparation - 18 October 2026

Version manifests and changelog now identify v0.1.12. Previous reports below are historical evidence, not verification of this final artifact. Website: four tests, ESLint, production build, and 39-page HTTP smoke passed. App: 26 frontend tests, 29 Rust tests, and 26 documentation pages passed validation. The rebuilt orphan guard, owned-process/locked-file helper tests, and compiled NSIS replacement/website-preservation tests passed. The v0.1.12 integration harness passed simultaneous PHP 8.3/8.5 HTTP and HTTPS, versioned ini/extensions, missing-version rejection, persistence and reset isolation in a disposable profile. New website captures use the installed internal v0.1.15 build, explicitly captioned.

The release metadata generator now requires an exact version/architecture match and its paired signature, rejects an older signature, and uses a UTC timestamp.

Do not announce the candidate as publicly available until uploaded and final installer qualification is complete. Users of internal 0.1.13ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Å“0.1.15 builds need a manual install because semantic-version updaters do not offer a lower version automatically. Keep the installed internal build until the public candidate is tested; do not uninstall to work around upgrade failures.

### Final candidate artifact

- Version: 0.1.12 (built 18 October 2026).
- File: `src-tauri/target/release/bundle/nsis/DevStackBox_0.1.12_x64-setup.exe`
- Size: 187052439 bytes.
- SHA-256: see [GitHub release v0.1.12](https://github.com/DevStackBox/DevStackBox/releases/tag/v0.1.12) asset digest (`E3F2F4CA76254F14DA52A02A17BC2B6FE9222C1861084CF0CE6172C849F292E3` as of publish).
- Updater artifact signature and signed comment independently verified against the configured public key.
- Matching `release/latest.json` generated; root `latest.json` synchronized as staged release metadata. Publish only alongside the matching artifact; do not deploy this feed ahead of the release.
- Windows Authenticode status: NotSigned. Updater signing is not Windows publisher signing.
- This final artifact has not been installed or published. Final installation and clean-machine qualification remain pending.
- Cleanup left one dummy metadata-test folder after automatic approval review blocked its recursive removal; no reason beyond blocked by policy was returned.

---

## Internal evidence: HTTPS-RELEASE-VALIDATION.md

# DevStackBox 0.1.12 validation - 18 October 2026

## Build and upgrade

- Windows x64 NSIS installer and updater signature generated successfully.
- Installer: `src-tauri/target/release/bundle/nsis/DevStackBox_0.1.12_x64-setup.exe`
- Size: 187,098,690 bytes.
- SHA256: `326b1536801644b0fee2c37f6eb388d27b969fbdfc1a1bd9aa8bc7a49df9186c`
- Upgrade exercised at `C:\devstackbox`; installed product version is 0.1.12.
- SHA256 comparison against the pre-upgrade www manifest: zero existing project
  files changed or missing. Backup is under ignored `review-artifacts/upgrade-backup`.
- Installer automatically launched per-user localhost certificate setup. The user
  handled the Windows trust prompt. HTTPS enabled marker exists; no setup error
  was observed after completion.
- Installed localhost on port 443 returned HTTP 200 with normal Windows trust
  validation. The managed health endpoint returned the expected localhost marker
  `49960de5880e8c687434170f6476605b8fe4aeb9a28632c7995cf3ba831d9763`.

## Tests completed

- 21 frontend tests passed; TypeScript check passed.
- 24 Rust library tests passed.
- Production frontend/release build, documentation validation and release-input
  verification passed. Existing Vite chunk-size warnings remain.
- Isolated Windows integration run passed: trusted localhost and .test host,
  PHP execution, public document root containing spaces, phpMyAdmin isolation,
  invalid/reserved names, duplicate hostname, editing, occupied HTTPS-port
  rollback, damaged-key repair and profile restoration. Overlapping configuration
  operations were rejected by the shared lock.
- Chrome opened the isolated localhost HTTPS page without an interstitial.
  Final installed verification used Windows HTTPS requests because browser
  automation was disabled in Work settings at that point.
- Desktop Projects list and connection form reviewed; Escape cancellation checked.
- Temporary repository Apache stopped and isolated test CA trust removed.
  Installed localhost still returned HTTP 200 afterward.

## Remaining release qualification

This is a tested local build, not a claim that every planned acceptance case has
passed. Clean-machine install, alternate administrator credentials, multiple
Windows accounts, Firefox/managed-browser policy, offline WebView2 installation,
two independently mapped project hosts, rename/disable/remove permission denial,
full responsive/theme/language matrix, and automatic per-account uninstall trust
cleanup remain to qualify. CA removal instructions are in `docs/LOCAL-HTTPS.md`.
Handled-failure rollback is implemented; crash-proof durable transactions are not.
The updater signature is not Windows Authenticode publisher signing.

No public release, repository push, or website publication was performed.

---

## Internal evidence: PROJECTS-RELEASE-VALIDATION.md

# DevStackBox 0.1.13 local installer candidate

## Included

- Project details with full-page website editing, stable links through renames,
  folder access and a link to existing PHP management.
- Separate HTTPS trust and HTTP website response diagnostics, empty/missing root
  guidance and saved/generated Apache configuration warnings.
- HTTPS setup/renewal refuses to overwrite a generated site with no active saved
  record, before changing files or restarting Apache. Reconnect the existing folder
  from Projects after reviewing the configuration; this does not diagnose the
  original cause of the mismatch.
- AI/MCP integration is excluded. Per-project PHP/terminals, database linking,
  Git/SSH and on-demand framework recipes remain future work.

## Validation

- 29 Rust library tests passed, including the renewal preservation regression.
- 25 frontend tests, TypeScript and documentation validation passed.
- Frontend production build passed with existing size/mixed-import warnings.
- Installer inputs verified, including bundled mkcert checksum.
- Compiled release executable reports 0.1.13. The isolated
  `scripts/verify-project-upgrade-guard.ps1` check passed: orphan-site HTTPS setup
  exits with the expected error, saved/generated configuration hashes are unchanged,
  and no CA or HTTPS-enabled marker is created.
- Existing configuration files were copied without overwriting prior backups to
  `review-artifacts/0.1.13-preinstall-config` before packaging. No CA keys were copied.
- This build has not been installed over the user's 0.1.12 installation.
  Native visual review and clean-install/upgrade qualification remain pending.
- No public release or repository push. Updater signatures are distinct from
  Windows Authenticode publisher signing.

## Manual check after installation

1. Confirm About displays 0.1.13.
2. Open Projects. If the existing a.test mismatch appears, review the warning and
   connect the existing `C:\devstackbox\www\a` folder with hostname `a.test`.
3. Choose Manage project; check that editing opens on a full page.
4. Use Check health and compare Website response with HTTPS / SSL.
5. Save a hostname edit and confirm the same details page remains available.
6. Verify existing project files and databases remain available after upgrade.

## Final artifact

- Installer: `src-tauri/target/release/bundle/nsis/DevStackBox_0.1.13_x64-setup.exe`
- Product version: 0.1.13; size: 187,108,516 bytes.
- SHA256: `cd716b24c958b976889fb9361e9b4fbd4a808871c6b6ef7a366691559df67a17`.
- Updater `.sig` and checksum `.sha256` accompany the installer. Signature and
  trusted-comment signature independently verified against the configured updater
  public key using Node's Ed25519 verification and BLAKE2b prehash.
- Windows Authenticode status: NotSigned.
- Final signed installer build succeeded on 18 October 2026. No installation was
  performed; installation testing is the next manual step.

---

## Internal evidence: UPGRADE-RELEASE-VALIDATION.md

# DevStackBox 0.1.14 manual-upgrade fix

## Cause and changes

The old NSIS process commands passed doubled single quotes to PowerShell, producing
parser errors. Process detection interpreted the error exit code as "not running";
the force-stop commands also had invalid quoting. A read-only reproduction against
the original generated command returned the PowerShell parser errors and exit 1.
The early wizard-page stop also ran before its maintenance executable was extracted.

The upgrade now runs a packaged PowerShell file from the installer temporary
directory, after closing the GUI and before copying application files. It attempts
graceful shutdown through the installed application, handles owned Windows services,
then stops remaining owned processes and verifies they have exited. Ownership uses
an exact installation-directory prefix with a separator; other installations are
not targeted. Live processes with unavailable paths cause an error, while processes
that exited during enumeration are ignored. Program EXE/DLL files must pass an
exclusive-open check before copying proceeds. Query, permission, shutdown and file
lock errors abort installation with a nonzero result and visible diagnostics.

The premature wizard-page stop and maintenance executable copy were removed.
Legacy uninstall/process snippets also received corrected quoting. Existing website
backup directories are no longer deleted on retry; a failed www preservation or
restoration aborts rather than continuing or scheduling deletion after reboot.

## Checks completed

- `scripts/test-upgrade-stop.ps1`: running process inside an installation with
  spaces stopped; same-name process in a sibling-prefix directory stayed running;
  locked DLL rejected without changing content; retry and fresh install passed.
- `scripts/test-nsis-upgrade-stop.ps1`: compiled the actual NSIS stop function and
  embedded helper; a locked DLL caused nonzero exit before a payload marker could
  be written; releasing the lock allowed the payload marker on retry.
- The compiled NSIS test also confirmed that an existing `_www_preserve` backup
  survives retry, a locked website folder aborts before payload writes, and backup
  succeeds once that lock is released.
- Ran the new helper against the actual `C:\devstackbox` installation. Apache and
  MySQL stopped, remaining GUI exited, and installed program files passed lock
  checks. A subsequent process query found no owned running app/web/database service.
- Existing installed files were not upgraded by these tests. Services were left
  stopped for the user's next installation attempt.

## Limits

The complete new installer has not yet been run through an upgrade. Multi-account
elevation, restrictive enterprise policies, reboot interruption, third-party programs
reopening files between check and copy, and website-backup recovery need further
qualification. No claim is made that a preflight check eliminates every possible
Windows file-lock race. No public release or repository push was performed.

## Final artifact

- `src-tauri/target/release/bundle/nsis/DevStackBox_0.1.14_x64-setup.exe`
- Product version verified: 0.1.14. Size: 187,114,185 bytes.
- SHA256: `ab77e1becfbdc7933fd8d90f0da62f1d37b6f00e418674e351bb74c5237bc042`.
- Installer build and release-input validation succeeded. Updater artifact and
  trusted-comment signatures verified independently against the configured public
  key. Adjacent `.sig` and `.sha256` files are available.
- Production frontend build passed with the existing chunk-size/import warnings.
- Installer has not been publicly published or installed over the user's current
  copy. Windows Authenticode signing is still not configured.

---

## Internal evidence: PROJECT-PHP-VALIDATION.md

# DevStackBox 0.1.15 project PHP selection

## Included

- Projects and discovered folders display one item per row at all window sizes.
- Project rows show their pinned PHP version or the global-default setting.
- Project details lists only versions reported installed by PHP management, plus
  Use global default. Installing a version stays in the existing PHP Versions page.
- A project selection is persisted by stable project ID. Website edits preserve
  the selection. HTTP and HTTPS virtual hosts resolve the pinned executable directory
  directly, without changing the shared current junction or other projects.
- The backend rejects unsupported, missing/incomplete and invalid runtime installs.
  Applying uses the existing Apache validation/restart/rollback path.
- Pinning initially creates a per-version configuration at
  `config/php-runtimes/<version>/php.ini`, using that installed runtime's template,
  its extension directory, essential extensions, session directory and log path.
  Existing global php.ini customizations are not copied to pinned runtime configs.

## Validation

- 26 frontend tests passed, including hiding uninstalled versions, applying a
  project version without a global switch/download, and resetting to default.
- 29 Rust library tests passed; TypeScript and documentation checks passed.
- `cargo run --example project_php_smoke` passed in an isolated review profile:
  two concurrent virtual hosts served PHP 8.3 and 8.5 over both HTTP and HTTPS;
  loaded ini and extension directories matched the chosen branch; unsupported
  selection was rejected; selections persisted; changing the first site to 8.5
  changed its live response; resetting it restored 8.3 while the second stayed 8.5.
- Test PHP 8.5 was copied from the already downloaded installed runtime into the
  ignored development runtime folder. It is not added to the installer payload.
- Test TLS trust was confined to the HTTP client's certificate store. No Windows
  CA trust or hosts-file change was made. The test Apache process was stopped.
- Production frontend build succeeded with existing bundle/import warnings.

## Remaining scope

Project-aware terminals, per-version configuration/extension editing in the UI,
framework installers and the rest of the roadmap remain separate work. Terminals
currently use the global default; this release selects website PHP only. Native
visual review and installed upgrade testing remain pending. AI integration is excluded.

## Installer

- `src-tauri/target/release/bundle/nsis/DevStackBox_0.1.15_x64-setup.exe`
- Size: 187,084,846 bytes.
- SHA256: `4012b3f81b380fb71a2f870474454f5f951707f968fa3fa52a56a34cc70cad42`.
- Release build succeeded. Updater artifact and trusted-comment signatures verified
  against the configured public key. Adjacent `.sig` and `.sha256` files are present.
- Generated installer resources were checked: PHP 8.5 and test-profile runtime
  configurations are not bundled. Windows publisher signing remains unconfigured.
- No installation or public release was performed during this change.
