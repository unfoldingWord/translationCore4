// Shared foreign-Burrito fixture helpers. ZIP dependencies are resolved only inside a test.
import fs from 'node:fs';
import path from 'node:path';
import { createRequire } from 'node:module';
import { REPO } from '../env-rust.mjs';

export function filesOf(root, rel = '') {
  const out = {};
  for (const entry of fs.readdirSync(path.join(root, rel), { withFileTypes: true })) {
    const at = rel ? `${rel}/${entry.name}` : entry.name;
    if (entry.isDirectory()) Object.assign(out, filesOf(root, at));
    else out[at] = fs.readFileSync(path.join(root, at));
  }
  return out;
}

export function zipped(name, files) {
  const modules = process.env.PLAYWRIGHT_MODULE ? path.dirname(process.env.PLAYWRIGHT_MODULE) : path.join(REPO, 'parity', 'tc4-baseline', 'node_modules');
  const fflate = createRequire(import.meta.url)(path.join(modules, 'fflate'));
  return { name, mimeType: 'application/zip', buffer: Buffer.from(fflate.zipSync(Object.fromEntries(Object.entries(files).map(([at, bytes]) => [at, new Uint8Array(bytes)])))) };
}
