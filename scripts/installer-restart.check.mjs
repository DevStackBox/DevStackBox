import assert from "node:assert/strict";
import { closeSync, existsSync, mkdtempSync, openSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { execFileSync, spawn, spawnSync } from "node:child_process";
import { once } from "node:events";
import { setTimeout as delay } from "node:timers/promises";
import test from "node:test";

const read = path => readFileSync(new URL("../src-tauri/" + path, import.meta.url), "utf8");
const template = read("templates/installer.nsi");
const hooks = read("nsis/hooks.nsh");

const compiler = join(process.env.LOCALAPPDATA ?? "", "tauri", "NSIS", "Bin", "makensis.exe");
test("the installer holds the desktop marker across the entire payload", () => {
  const pre = hooks.split("!macro NSIS_HOOK_PREINSTALL")[1].split("!macroend")[0];
  assert.match(pre, /EnsureVisualCppRuntime[\s\S]*SetOverwrite off\s+File "\/oname=desktop.owner"[\s\S]*SetOverwrite on\s+!insertmacro DsbAcquireInstallation[\s\S]*InstallBegin/);
  const install = template.split("!insertmacro NSIS_HOOK_PREINSTALL")[1].split("SectionEnd")[0];
  assert.match(install, /File "\$\{MAINBINARYSRCPATH\}"[\s\S]*!= "desktop.owner"[\s\S]*!insertmacro NSIS_HOOK_POSTINSTALL[\s\S]*!insertmacro DsbReleaseInstallation/);
});

test("setup excludes competing launches through file replacement and releases before restart",
  { skip: process.platform !== "win32" || !existsSync(compiler) }, async () => {
    const dir = mkdtempSync(join(tmpdir(), "dsb-lock-"));
    const marker = join(dir, "desktop.owner");
    const probe = join(dir, "probe.exe");
    try {
      writeFileSync(marker, "existing");
      writeFileSync(join(dir, "seed"), "new");
      const bootstrap = hooks.match(/SetOverwrite off\s+File "\/oname=desktop.owner"[\s\S]*?!insertmacro DsbAcquireInstallation/)[0];
      const macros = hooks.match(/Var DsbOwnerHandle[\s\S]*?!macro DsbReleaseInstallation[\s\S]*?!macroend/)[0];
      const script = [
        '!include "LogicLib.nsh"', 'Name "Lock test"', 'OutFile "probe.exe"',
        'RequestExecutionLevel user', 'SilentInstall silent', macros,
        'Section', 'StrCpy $INSTDIR "$EXEDIR"', 'SetOutPath "$INSTDIR"',
        bootstrap.replace('${DSB_OWNER_FILE}', 'seed'),
        'FileOpen $1 "$INSTDIR\\ready" w', 'FileClose $1', 'Sleep 1500',
        '!insertmacro DsbReleaseInstallation', 'ClearErrors',
        'FileOpen $1 "$INSTDIR\\desktop.owner" r', 'IfErrors 0 +2', 'SetErrorLevel 99',
        'FileClose $1', 'SectionEnd',
      ].join("\n");
      writeFileSync(join(dir, "probe.nsi"), script);
      execFileSync(compiler, ["/V2", "probe.nsi"], { cwd: dir });
      const fd = openSync(marker, "r");
      try {
        const blocked = spawnSync(probe, [], { cwd: dir, timeout: 10000 });
        assert.equal(blocked.status, 1);
        assert.ok(!existsSync(join(dir, "ready")));
      } finally { closeSync(fd); }
      const child = spawn(probe, [], { cwd: dir, timeout: 10000 });
      const exit = once(child, "exit");
      try {
        while (!existsSync(join(dir, "ready")) && child.exitCode === null && child.signalCode === null) await delay(25);
        assert.ok(existsSync(join(dir, "ready")));
        assert.throws(() => readFileSync(marker), { code: "EBUSY" });
      } finally { assert.equal((await exit)[0], 0); }
      assert.equal(readFileSync(marker, "utf8"), "existing");
      rmSync(marker);
      const fresh = spawnSync(probe, [], { cwd: dir, timeout: 10000 });
      assert.equal(fresh.status, 0);
      assert.equal(readFileSync(marker, "utf8"), "new");
    } finally {
      rmSync(dir, { recursive: true, force: true, maxRetries: 3 });
    }
  });
test("3010 exits before file replacement or restart on fresh install and update",
  { skip: process.platform !== "win32" || !existsSync(compiler) }, () => {
    const dir = mkdtempSync(join(tmpdir(), "dsb-reboot-"));
    try {
      const macro = hooks.match(/!macro RequireWindowsRestart\s[\s\S]*?!macroend/)[0];
      assert.match(hooks, /\$R0 == 3010\s+!insertmacro RequireWindowsRestart/);
      // Use the real macro in a disposable installer. No elevation or reboot.
      const script = [
        '!include "LogicLib.nsh"', 'Name "Restart test"', 'OutFile "probe.exe"',
        'RequestExecutionLevel user', 'SilentInstall silent', macro,
        'Section', 'StrCpy $INSTDIR "$EXEDIR"', '!insertmacro RequireWindowsRestart',
        'SetErrorLevel 99', 'SectionEnd',
        'Function .onInstSuccess', 'SetErrorLevel 98', 'FunctionEnd',
      ].join("\n");
      writeFileSync(join(dir, "probe.nsi"), script);
      execFileSync(compiler, ["/V2", "probe.nsi"], { cwd: dir });
      for (const upgrade of [false, true]) {
        if (upgrade) writeFileSync(join(dir, "devstackbox.exe"), "fixture");
        const result = spawnSync(join(dir, "probe.exe"), [], { cwd: dir, timeout: 15000 });
        assert.equal(result.status, 3010, result.error?.message);
      }
    } finally {
      rmSync(dir, { recursive: true, force: true, maxRetries: 3 });
    }
  });

test("only Finish and the passive/silent restart path may launch the desktop", () => {
  assert.doesNotMatch(hooks, /RunAsUser|--setup-local-https/i);
  assert.doesNotMatch(template, /--setup-local-https/i);
  assert.equal(template.match(/::RunAsUser/g)?.length, 2);
  for (const name of ["RunMainBinary", ".onInstSuccess"]) {
    const body = template.split("Function " + name)[1].split("FunctionEnd")[0];
    assert.equal(body.match(/::RunAsUser/g)?.length, 1);
    if (name === ".onInstSuccess") {
      assert.match(body, /PassiveMode[\s\S]*Silent[\s\S]*"\/R"[\s\S]*::RunAsUser/);
    }
  }
});

test("skipping HTTPS selection preserves the marker and the desktop handles setup", () => {
  assert.match(template, /StrCpy \$EnableLocalHttps ""/);
  assert.match(template, /NSD_GetState\} \$LocalHttpsCheckbox \$EnableLocalHttps/);
  const post = hooks.split("!macro NSIS_HOOK_POSTINSTALL")[1].split("!macroend")[0];
  assert.match(post, /\$EnableLocalHttps == ""\s+DetailPrint "[^"]+"\s+\$\{ElseIf\} \$EnableLocalHttps = 1/);
  assert.match(post, /FileOpen .*https-autosetup[\s\S]*Delete .*https-autosetup/);
  assert.match(read("src/lib.rs"), /join\("https-autosetup"\)\.exists\(\)[\s\S]*ssl::provision\(\)/);
});
