// S0.4 夹具移植：把源项目测试夹具复制到 crates/xyz-core/tests/fixtures/（只读源项目）。
// 用法：node scripts/copy-fixtures.mjs
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(__dirname, '..');
const srcRoot = process.env.XYZ_SRC || 'F:/demo/comfyui-xyz-demo/desktop-source';
const outRoot = path.join(root, 'crates', 'xyz-core', 'tests', 'fixtures');

function copyDir(relSrc, relOut, filter = () => true) {
  const from = path.join(srcRoot, relSrc);
  const to = path.join(outRoot, relOut);
  fs.mkdirSync(to, { recursive: true });
  const copied = [];
  for (const name of fs.readdirSync(from).sort()) {
    if (!filter(name)) continue;
    fs.copyFileSync(path.join(from, name), path.join(to, name));
    copied.push(name);
  }
  return copied;
}

const wardrobe = copyDir('src/lib/wardrobe/__fixtures__', 'wardrobe', (n) => n.endsWith('.json'));
const workflows = copyDir('src/data/workflows', 'workflows', (n) => n.endsWith('.json'));

// multiTemplate.ts → multiTemplate.json（对象字面量求值后序列化）
{
  const text = fs.readFileSync(path.join(srcRoot, 'src/data/multiTemplate.ts'), 'utf8');
  const start = text.indexOf('= {');
  const end = text.indexOf('export function cloneMultiCharacterConfig');
  if (start < 0 || end < 0) throw new Error('multiTemplate.ts 结构变化，无法抽取');
  const literal = text.slice(start + 2, text.lastIndexOf('};', end) + 1);
  const obj = new Function(`return (${literal});`)();
  fs.mkdirSync(path.join(outRoot, 'multi'), { recursive: true });
  fs.writeFileSync(path.join(outRoot, 'multi', 'multiTemplate.json'), JSON.stringify(obj, null, 2) + '\n');
}

console.log('wardrobe fixtures:', wardrobe.length, wardrobe.join(', '));
console.log('workflow fixtures:', workflows.length, workflows.join(', '));
console.log('multi template: multi/multiTemplate.json');
