import { readdirSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, join, resolve } from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('..', import.meta.url));
const mode = process.argv[2] ?? 'all';
if (!['all', 'unit', 'browser', 'install-browser'].includes(mode)) {
  throw new Error(`Unknown test mode: ${mode}`);
}
if (Number(process.versions.node.split('.')[0]) < 24) {
  throw new Error('The frontend test suite requires Node.js 24 or newer (including native TypeScript support).');
}
const env = { ...process.env,
  PLAYWRIGHT_BROWSERS_PATH: process.env.PLAYWRIGHT_BROWSERS_PATH
    || resolve(root, '../.cargo/playwright-browsers') };
let args;
if (mode === 'install-browser') {
  const require = createRequire(import.meta.url);
  args = [join(dirname(require.resolve('playwright/package.json')), 'cli.js'), 'install', 'chromium', '--only-shell'];
} else {
  const files = readdirSync(new URL('.', import.meta.url))
    .filter(name => /\.test\.(mjs|ts)$/.test(name))
    .filter(name => mode === 'all' || name.includes('.browser.') === (mode === 'browser'))
    .sort().map(name => join('tests', name));
  if (!files.length) throw new Error(`No tests found for ${mode}`);
  console.log(`Running ${mode} frontend tests (${files.length} files). No implicit skips.`);
  if (mode !== 'unit') console.log('Browser setup, if needed: pnpm run test:setup');
  args = ['--experimental-vm-modules', '--test', ...process.argv.slice(3), ...files];
}
const result = spawnSync(process.execPath, args, { cwd: root, env, stdio: 'inherit' });
if (result.error) throw result.error;
process.exit(result.status ?? 1);
