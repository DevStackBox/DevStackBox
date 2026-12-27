import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { stagePhpMyAdmin } from "./stage-phpmyadmin.mjs";
const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const pkg = JSON.parse(fs.readFileSync(path.join(root, "package.json")));
const config = JSON.parse(fs.readFileSync(path.join(root, "src-tauri/tauri.conf.json")));
if (config.bundle.resources["../packaging/phpmyadmin-runtime"] !== "phpmyadmin" || config.bundle.resources["../phpmyadmin"]) throw new Error("Installer must use only the staged phpMyAdmin payload");
if (config.bundle.resources["../desktop.owner"] !== "desktop.owner" || !fs.statSync(path.join(root, "desktop.owner")).isFile()) {
  throw new Error("Installer must include the desktop ownership marker beside the executable");
}
stagePhpMyAdmin();
// Require a deliberate review when a vendor refresh changes these local fixes.
const pmaRoot = path.join(root, "packaging/phpmyadmin-runtime");
const reviewed = JSON.parse(fs.readFileSync(path.join(root, "scripts/phpmyadmin-security.json")));
if (fs.existsSync(path.join(pmaRoot, "setup"))) throw new Error("Unexpected phpMyAdmin setup directory");
for (const [file, expected] of Object.entries(reviewed)) {
  const source = fs.readFileSync(path.join(pmaRoot, file), "utf8").replaceAll("\r\n", "\n");
  if (createHash("sha256").update(source).digest("hex") !== expected) {
    throw new Error("Review phpMyAdmin security fixes before packaging " + file);
  }
}
if (config.bundle.resources["../packaging/php-cli"] !== "bin") throw new Error("Installer must include the PHP CLI launcher");
execFileSync(process.execPath, [path.join(root, "scripts/build-php-cli.mjs")], { stdio: "inherit" });
const cargo = fs.readFileSync(path.join(root, "src-tauri/Cargo.toml"), "utf8");
if (config.version !== pkg.version || !cargo.includes(`version = "${pkg.version}"`)) throw new Error("Release versions disagree");
const installerHooks = fs.readFileSync(path.join(root, "src-tauri/nsis/hooks.nsh"), "utf8");
if (!installerHooks.includes('ReadRegStr $R7 HKCU "${UNINSTKEY}" "InstallLocation"') || !installerHooks.includes('DeleteRegKey HKCU "${UNINSTKEY}"')) {
 throw new Error("Installer must remove a stale same-path per-user uninstall registration when migrating to a machine install");
}
for (const rel of ["apache/bin/httpd.exe", "apache/bin/openssl.exe", "mysql/bin/mysqld.exe", "mysql/bin/mysql.exe", "mysql/bin/mysqldump.exe", "mysql/bin/mysqladmin.exe", "php/8.3/php.exe", "php/8.3/php-cgi.exe", "packaging/php-cli/php.exe"]) {
 const file = path.join(root, rel);
 const fd = fs.openSync(file, "r"); const magic = Buffer.alloc(2); fs.readSync(fd, magic); fs.closeSync(fd);
 if (magic.toString() !== "MZ" || fs.statSync(file).size < 4096) throw new Error(`Missing or invalid bundled binary: ${rel}`);
}
for (const rel of ["phpmyadmin/index.php", "phpmyadmin/config.inc.php", "docs/images/logo/icon-512.png", "src-tauri/icons/icon.ico"]) if (!fs.existsSync(path.join(root, rel))) throw new Error(`Missing resource: ${rel}`);
const pmaConfig = fs.readFileSync(path.join(root, "phpmyadmin/config.inc.php"), "utf8");
if (!/AllowNoPassword'\]\s*=\s*true/.test(pmaConfig)) throw new Error("phpmyadmin/config.inc.php must set AllowNoPassword = true for local empty root login");
const mysqld = path.join(root, "mysql/bin/mysqld.exe");
const phpExe = path.join(root, "php/8.3/php.exe");
const phpVersion = execFileSync(phpExe, ["-n", "-r", "echo PHP_VERSION;"], { encoding: "utf8", windowsHide: true }).trim();
const policy = JSON.parse(fs.readFileSync(path.join(root, "config/runtime-policy.json"), "utf8"));
const phpResources = Object.entries(config.bundle.resources).filter(pair =>
  pair.some(item => item.replaceAll("\\", "/").split("/").some(part => part.toLowerCase() === "php"))
);
if (phpResources.length !== 1 || config.bundle.resources["../php/8.3"] !== "php/8.3") {
  throw new Error("Only PHP 8.3 may be bundled. PHP 8.2, 8.4 and 8.5 are optional downloads.");
}
const bundled = policy.phpBranches.filter(rule => rule.branch === policy.defaultPhpBranch);
if (policy.schemaVersion !== 1 || policy.platform !== "windows-x64" || bundled.length !== 1 ||
    policy.defaultPhpBranch !== "8.3" || !phpVersion.startsWith(policy.defaultPhpBranch + ".")) {
  throw new Error("Unsupported runtime policy or mismatched PHP branch");
}
const [phpRule] = bundled;

function parseRelease(version) {
  const m = /^(\d+)\.(\d+)\.(\d+)(?:-(\d+))?$/.exec(version);
  if (!m) return null;
  return [Number(m[1]), Number(m[2]), Number(m[3]), Number(m[4] ?? 0)];
}
function runtimeMatchesRelease(runtime, release) {
  const a = parseRelease(runtime);
  const b = parseRelease(release);
  if (!a || !b || a[0] !== b[0] || a[1] !== b[1] || a[2] !== b[2]) return false;
  return a[3] === 0 || a[3] === b[3];
}
function releaseAtLeast(release, minimum) {
  const a = parseRelease(release);
  const b = parseRelease(minimum);
  if (!a || !b) return false;
  for (let i = 0; i < 3; i++) if (a[i] !== b[i]) return a[i] > b[i];
  return a[3] >= b[3];
}

const receiptPath = path.join(root, "php/8.3/.devstackbox-release.json");
if (!fs.existsSync(receiptPath)) throw new Error("Bundled PHP 8.3 must include .devstackbox-release.json (run scripts/refresh-php-bundle.ps1)");
const receipt = JSON.parse(fs.readFileSync(receiptPath, "utf8"));
const packageRelease = receipt.release;
const exeHash = createHash("sha256").update(fs.readFileSync(phpExe)).digest("hex");
if (typeof packageRelease !== "string" || !releaseAtLeast(packageRelease, phpRule.securityMinimum)) {
  throw new Error(`Bundled PHP package release must be at least ${phpRule.securityMinimum}; got ${packageRelease}`);
}
if (receipt.exeSha256 !== exeHash) throw new Error("Bundled PHP exeSha256 does not match php/8.3/php.exe");
if (typeof receipt.archiveSha256 !== "string" || !/^[0-9a-f]{64}$/i.test(receipt.archiveSha256)) {
  throw new Error("Bundled PHP receipt must include archiveSha256");
}
if ((process.argv.includes("--candidate") || packageRelease === phpRule.candidate) &&
    (packageRelease !== phpRule.candidate || receipt.archiveSha256.toLowerCase() !== phpRule.sha256)) {
  throw new Error(`The reviewed candidate requires PHP ${phpRule.candidate} with its pinned archive digest. Found ${packageRelease}.`);
}
if (!runtimeMatchesRelease(phpVersion, packageRelease)) {
  throw new Error(`PHP_VERSION ${phpVersion} does not match package release ${packageRelease}`);
}
console.log(`Bundled PHP package release: ${packageRelease} (PHP_VERSION ${phpVersion})`);
const mysqlVersion = execFileSync(mysqld, ["--no-defaults", "--version"], { encoding: "utf8" });
if (!/Ver 8\.4\./.test(mysqlVersion)) throw new Error(`Expected bundled MySQL 8.4.x, got: ${mysqlVersion.trim()}`);
if (process.argv.includes("--candidate")) {
  for (const resource of Object.keys(config.bundle.resources)) {
    const dir = path.resolve(root, "src-tauri", resource);
    if (fs.statSync(dir).isDirectory() && fs.readdirSync(dir, { recursive: true }).some(file => /\.pdb$/i.test(file))) {
      throw new Error("Remove debug symbols from " + resource);
    }
  }
  for (const asset of ["js/dist/ajax.js", "vendor/williamdes/mariadb-mysql-kbs/dist/merged-ultraslim.json"]) {
    fs.accessSync(path.join(root, "packaging/phpmyadmin-runtime", asset));
  }
  const apache = execFileSync(path.join(root, "apache/bin/httpd.exe"), ["-v"], { encoding: "utf8" });
  const pma = fs.readFileSync(path.join(root, "packaging/phpmyadmin-runtime/libraries/classes/Version.php"), "utf8");
  const mysqlBuild = execFileSync("powershell.exe", [
    "-NoProfile", "-NonInteractive", "-File", path.join(root, "scripts/verify-mysql-build.ps1"),
    "-Tree", path.join(root, "mysql"), "-Version", policy.runtimeCandidates.mysql, "-ReportOnly",
  ], { encoding: "utf8", windowsHide: true }).trim();
  const actual = {
    apache: /Apache\/(\S+)/.exec(apache)?.[1],
    mysql: mysqlBuild,
    phpMyAdmin: /\bconst VERSION\s*=\s*'([^']+)'/.exec(pma)?.[1],
    PHP: packageRelease,
  };
  const expected = { ...policy.runtimeCandidates, PHP: phpRule.candidate };
  const mismatches = Object.entries(actual)
    .filter(([key, value]) => !value || value !== expected[key])
    .map(([key, value]) => `${key} requires ${expected[key]}, found ${value ?? "unknown"}`);
  if (mismatches.length) throw new Error("Runtime candidate mismatch. " + mismatches.join(". "));
}

const composer = fs.readFileSync(path.join(root, "tools/composer/composer.phar"));
if (config.bundle.resources["../tools/composer"] !== "tools/composer" ||
    createHash("sha256").update(composer).digest("hex") !== "564e8ef1c09f08d3e3244b652e61379ee5153a8ea014debce0490ac9f81ec8de" ||
    !fs.statSync(path.join(root, "tools/composer/LICENSE")).isFile()) throw new Error("Composer 2.11.4 or license missing or invalid");
const mkcert = fs.readFileSync(path.join(root, "tools/mkcert/mkcert.exe"));
if (createHash("sha256").update(mkcert).digest("hex") !== "d2660b50a9ed59eada480750561c96abc2ed4c9a38c6a24d93e30e0977631398") throw new Error("mkcert v1.4.4 Windows x64 checksum mismatch");
if (!fs.existsSync(path.join(root, "tools/mkcert/LICENSE"))) throw new Error("mkcert license missing");
console.log(`Release inputs verified: ${pkg.version}`);
