import { fileURLToPath } from "node:url";
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { policy, exclusion, stagePhpMyAdmin, verifyStage } from "./stage-phpmyadmin.mjs";
import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import { JSDOM } from "jsdom";

const vendorFile = file => fs.readFileSync(new URL("../phpmyadmin/" + file, import.meta.url), "utf8").replaceAll("\r\n", "\n");

test("packaged Designer history renders a table name as a single text node", () => {
  const { window } = new JSDOM("<body></body>", { runScripts: "outside-only" });
  try {
    Object.assign(window, {
      AJAX: { registerOnload() {}, registerTeardown() {} },
      Functions: { getImage: () => "" }, Messages: {}, themeImagePath: "",
    });
    window.eval(vendorFile("js/vendor/jquery/jquery.min.js"));
    window.eval(vendorFile("js/dist/designer/history.js"));
    const label = "Sales & <b>Notes</b>";
    window.historyArray.push({
      getTab: () => label, getColumnName: () => "quantity",
      getType: () => "GroupBy", getAndOr: () => false,
    });
    window.document.body.innerHTML = window.DesignerHistory.display(0, 0);
    const heading = window.document.querySelector("h3.tiger a");
    assert.equal(heading.textContent, label);
    assert.equal(heading.childElementCount, 0);
  } finally { window.close(); }
});

test("reviewed phpMyAdmin files and WebAuthn validator survive a vendor refresh", () => {
  const pins = JSON.parse(fs.readFileSync(new URL("./phpmyadmin-security.json", import.meta.url)));
  assert.equal(Object.keys(pins).length, 7);
  for (const [file, hash] of Object.entries(pins)) {
    assert.equal(createHash("sha256").update(vendorFile(file)).digest("hex"), hash, file);
  }
});

test("Designer renders names as text in both JS trees and storage uses binary literals", () => {
  for (const tree of ["src", "dist"]) {
    assert.ok(vendorFile("js/" + tree + "/designer/history.js").includes(".text(temp).html() + '</a></h3>'"));
  }
  const designer = vendorFile("libraries/classes/Database/Designer/Common.php");
  const columns = vendorFile("libraries/classes/Database/CentralColumns.php");
  assert.equal(designer.match(/bin2hex\(json_encode\(/g)?.length, 2);
  assert.equal(columns.match(/bin2hex\(implode\(/g)?.length, 2);
});

test("PHP preference allowlist and early token rejection", { skip: process.platform !== "win32" }, () => {
  const common = vendorFile("libraries/classes/Common.php");
  const guard = common.indexOf("if ($request->isPost() && $token_mismatch)");
  assert.ok(guard > common.indexOf("self::checkTokenRequestParam();") && guard < common.indexOf("$request->getParsedBodyParam('sql_query'"));
  const controller = vendorFile("libraries/classes/Controllers/Config/SetConfigController.php");
  const pattern = controller.match(/preg_match\('([^']+)', \$key\)/)[1];
  const output = execFileSync(fileURLToPath(new URL("../php/8.3/php.exe", import.meta.url)), [
    "-n", "-r", "foreach(array_slice($argv,2) as $key) echo preg_match($argv[1], $key);",
    pattern, "NavigationWidth", "Console/Height", "2fa", "Other", "Console/", "Console/a/b",
  ], { windowsHide: true, encoding: "utf8" });
  assert.equal(output, "110000");
});

test("exclusions are narrow and keep runtime assets, translations and licenses", () => {
  assert.ok(exclusion("themes/metro/css/theme.css"));
  assert.ok(exclusion("tmp/twig/cache.php"));
  for (const file of ["themes/dot.gif", "themes/pmahomme/scss/_variables.scss", "js/vendor/a.js.map", "vendor/package/LICENSE", "vendor/package/src/runtime.php", "locale/ar/LC_MESSAGES/phpmyadmin.mo", "doc/html/index.html"]) assert.equal(exclusion(file), undefined);
  assert.throws(() => exclusion("../outside"));
});

test("upgrade cleanup removes only known unchanged files and preserves custom content and caches", { skip: process.platform !== "win32" }, () => {
  const repo = fs.mkdtempSync(path.join(os.tmpdir(), "dsb-pma-prune-test-"));
  const put = (relative, text) => { const file = path.join(repo, "phpmyadmin", relative); fs.mkdirSync(path.dirname(file), { recursive: true }); fs.writeFileSync(file, text); };
  try {
    put("themes/metro/original.txt", "original");
    put("themes/metro/modified.txt", "user edited");
    put("themes/metro/custom.txt", "custom");
    put("tmp/cache.php", "runtime");
    put("config.inc.php", "private config");
    const digest = text => createHash("sha256").update(text).digest("hex");
    const manifest = path.join(repo, "report.json");
    fs.writeFileSync(manifest, JSON.stringify({ schemaVersion: 1, excluded: [
      { path: "themes/metro/original.txt", sha256: digest("original") },
      { path: "themes/metro/modified.txt", sha256: digest("original") },
      { path: "tmp/cache.php", sha256: digest("runtime") },
      { path: "config.inc.php", sha256: digest("private config") },
    ] }));
    execFileSync("powershell.exe", ["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File", "src-tauri/nsis/prune-phpmyadmin.ps1", "-InstallRoot", repo, "-Manifest", manifest], { windowsHide: true });
    assert.equal(fs.existsSync(path.join(repo, "phpmyadmin/themes/metro/original.txt")), false);
    for (const file of ["themes/metro/modified.txt", "themes/metro/custom.txt", "tmp/cache.php", "config.inc.php"]) assert.ok(fs.existsSync(path.join(repo, "phpmyadmin", file)));
  } finally { fs.rmSync(repo, { recursive: true }); }
});

test("staging preserves source and bytes, replaces stale generated files, and fails before replacing good output", () => {
  const repo = fs.mkdtempSync(path.join(os.tmpdir(), "dsb-pma-test-"));
  const put = (file, data) => { fs.mkdirSync(path.dirname(path.join(repo, file)), { recursive: true }); fs.writeFileSync(path.join(repo, file), data); };
  try {
    fs.mkdirSync(path.join(repo, "packaging"));
    for (const file of policy.requiredFiles) if (file !== "devstackbox-theme.inc.php") put("phpmyadmin/" + file, "fixture: " + file);
    put("phpmyadmin/themes/metro/unused.css", "excluded");
    put("phpmyadmin/vendor/notice/LICENSE", "keep exact bytes\r\n");
    put("config/phpmyadmin.config.inc.php", "<?php\n$cfg['ThemeDefault'] = 'pmahomme';\n$cfg['ThemeManager'] = false;\n");
    put("config/phpmyadmin-theme.inc.php", "<?php // policy\n");
    const report = stagePhpMyAdmin(repo);
    assert.equal(report.excluded.length, 1);
    assert.equal(fs.readFileSync(path.join(repo, "phpmyadmin/config.inc.php"), "utf8"), "fixture: config.inc.php");
    assert.equal(fs.readFileSync(path.join(repo, "packaging/phpmyadmin-runtime/vendor/notice/LICENSE"), "utf8"), "keep exact bytes\r\n");
    put("packaging/phpmyadmin-runtime/obsolete.txt", "old");
    stagePhpMyAdmin(repo);
    assert.equal(fs.existsSync(path.join(repo, "packaging/phpmyadmin-runtime/obsolete.txt")), false);
    put("phpmyadmin/themes/new-upstream-theme/theme.json", "{}");
    assert.throws(() => stagePhpMyAdmin(repo), /Unexpected theme/);
    verifyStage(path.join(repo, "packaging/phpmyadmin-runtime"));
  } finally { fs.rmSync(repo, { recursive: true }); }
});

test("phpMyAdmin uses session keys and preserves custom login settings", { skip: process.platform !== "win32" }, () => {
  const php = new URL("../php/8.3/php.exe", import.meta.url);
  const probe = `$_COOKIE = [];
    require 'config/phpmyadmin.config.inc.php';
    if ($cfg['blowfish_secret'] !== '') exit(1);
    $cfg['Servers'][1]['port'] = 3399;
    $custom = random_bytes(32);
    $cfg['blowfish_secret'] = $custom;
    require 'config/phpmyadmin-theme.inc.php';
    if ($cfg['blowfish_secret'] !== $custom || $cfg['Servers'][1]['port'] !== 3399) exit(2);`;
  execFileSync(fileURLToPath(php), ["-n", "-r", probe], { cwd: fileURLToPath(new URL("../", import.meta.url)) });
});

test("managed cookie keys persist only within one Windows profile", { skip: process.platform !== "win32" }, () => {
  const base = fs.mkdtempSync(path.join(os.tmpdir(), "dsb-cookie-"));
  const read = user => {
    const profile = path.join(base, user, "devstackbox");
    for (const dir of ["tmp", "phpmyadmin"]) fs.mkdirSync(path.join(profile, dir), { recursive: true });
    return execFileSync(fileURLToPath(new URL("../php/8.3/php.exe", import.meta.url)),
      ["-n", "-d", "sys_temp_dir=" + path.join(profile, "tmp"), "-r",
       `$_COOKIE=[]; require 'config/phpmyadmin-theme.inc.php'; echo hash('sha256', $cfg['blowfish_secret']);`],
      { cwd: fileURLToPath(new URL("../", import.meta.url)), encoding: "utf8" });
  };
  try {
    const first = read("one");
    assert.equal(first, read("one"));
    assert.notEqual(first, read("two"));
    assert.equal(fs.statSync(path.join(base, "one/devstackbox/phpmyadmin/cookie.key")).size, 32);
  } finally { fs.rmSync(base, { recursive: true }); }
});
