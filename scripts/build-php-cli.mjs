import { mkdirSync, copyFileSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
const root = fileURLToPath(new URL('../', import.meta.url));
if (process.platform !== 'win32') throw new Error('The Windows PHP launcher must be built on Windows.');
mkdirSync(new URL('../packaging/php-cli/', import.meta.url), { recursive: true });
const scratch = mkdtempSync(join(tmpdir(), 'dsb-cli-'));
try {
  const exe = join(scratch, 'php.exe');
  execFileSync('rustc', ['--edition=2021', '-O', 'src-tauri/php-cli/main.rs', '-o', exe], { cwd: root, stdio: 'inherit' });
  copyFileSync(exe, join(root, 'packaging/php-cli/php.exe'));
  rmSync(join(root, 'packaging/php-cli/php.pdb'), { force: true });
} finally {
  rmSync(scratch, { recursive: true, force: true });
}
copyFileSync(new URL('../src-tauri/nsis/manage-php-path.ps1', import.meta.url), new URL('../packaging/php-cli/manage-php-path.ps1', import.meta.url));
console.log('Built native PHP console launcher.');
