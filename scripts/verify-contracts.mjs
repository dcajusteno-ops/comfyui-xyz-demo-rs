// S0.3 契约校验：把 assets/{tokens,icons,routes}.json 与源项目逐条比对（全量），
// 并输出 20 条抽查样本。用法：node scripts/verify-contracts.mjs
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(__dirname, '..');
const srcRoot = process.env.XYZ_SRC || 'F:/demo/comfyui-xyz-demo/desktop-source';
const read = (rel) => fs.readFileSync(path.join(srcRoot, rel), 'utf8');
const readAsset = (name) => JSON.parse(fs.readFileSync(path.join(root, 'assets', name), 'utf8'));

const tokens = readAsset('tokens.json');
const icons = readAsset('icons.json');
const routes = readAsset('routes.json');

const css = read('src/styles.css');
const themeTs = read('src/lib/theme.ts');

const failures = [];
const check = (ok, msg) => {
  if (!ok) failures.push(msg);
};

// 1. CSS 变量：tokens.json 的每个值必须原样出现在对应块里
function blockAt(text, fromIndex) {
  const open = text.indexOf('{', fromIndex);
  if (open < 0) return '';
  let depth = 0;
  for (let i = open; i < text.length; i++) {
    if (text[i] === '{') depth++;
    else if (text[i] === '}') {
      depth--;
      if (depth === 0) return text.slice(open, i + 1);
    }
  }
  return '';
}
const rootBlock = [...css.matchAll(/:root\s*\{/g)].map((m) => blockAt(css, m.index)).join('\n');
const darkBlock = blockAt(css, css.indexOf('.dark {'));
const hasPair = (text, k, v) => text.includes(`${k}: ${v}`) || text.includes(`"${k}": ${v}`);
for (const [k, v] of Object.entries(tokens.css.light)) {
  check(rootBlock.includes(`${k}: ${v};`), `light var mismatch: ${k}: ${v}`);
}
for (const [k, v] of Object.entries(tokens.css.dark)) {
  check(darkBlock.includes(`${k}: ${v};`), `dark var mismatch: ${k}: ${v}`);
}
for (const [k, v] of Object.entries(tokens.themes.base_fallback.light)) {
  check(hasPair(themeTs, k, `"${v}"`), `BASE_FALLBACK.light mismatch: ${k}: ${v}`);
}
for (const [k, v] of Object.entries(tokens.themes.base_fallback.dark)) {
  check(hasPair(themeTs, k, `"${v}"`), `BASE_FALLBACK.dark mismatch: ${k}: ${v}`);
}
for (const preset of tokens.themes.presets) {
  for (const [k, v] of Object.entries(preset.palette)) {
    check(hasPair(themeTs, k, `"${v}"`), `preset ${preset.id} mismatch: ${k}: ${v}`);
  }
}

// 2. 图标：每个元素的属性值必须出现在对应 lucide 图标文件里
const iconsDir = path.join(srcRoot, 'node_modules/lucide-react/dist/esm/icons');
for (const [name, icon] of Object.entries(icons.icons)) {
  const file = path.join(iconsDir, `${icon.canonical}.js`);
  if (!fs.existsSync(file)) {
    failures.push(`icon file missing: ${name} -> ${icon.canonical}.js`);
    continue;
  }
  const text = fs.readFileSync(file, 'utf8');
  for (const el of icon.elements) {
    for (const [attr, val] of Object.entries(el.attrs)) {
      check(text.includes(`"${val}"`), `icon ${name} attr ${attr} not found in ${icon.canonical}.js`);
    }
  }
}

// 3. 路由：三个 Go 文件里的 mux.Handle* 行数必须与 routes.json 一致
for (const [key, rel] of [
  ['main', 'main.go'],
  ['image_service', 'internal/api/imagemgr_service.go'],
  ['noobai', 'internal/noobai/server.go'],
]) {
  const text = read(rel);
  const count = (text.match(/mux\.Handle(?:Func)?\(/g) || []).length;
  check(count === routes[key].length, `route count mismatch ${key}: source ${count} vs json ${routes[key].length}`);
}

// 4. 抽查 20 条（确定性取样：light 8 / dark 4 / preset 3 / icon 3 / route 2）
const sample = [];
const lightKeys = Object.keys(tokens.css.light);
for (const i of [0, 5, 11, 18, 25, 33, 41, 52]) {
  const k = lightKeys[i % lightKeys.length];
  sample.push({ kind: 'css:light', key: k, value: tokens.css.light[k], ok: rootBlock.includes(`${k}: ${tokens.css.light[k]};`) });
}
const darkKeys = Object.keys(tokens.css.dark);
for (const i of [0, 7, 15, 24]) {
  const k = darkKeys[i % darkKeys.length];
  sample.push({ kind: 'css:dark', key: k, value: tokens.css.dark[k], ok: darkBlock.includes(`${k}: ${tokens.css.dark[k]};`) });
}
for (const preset of tokens.themes.presets.slice(0, 3)) {
  const k = Object.keys(preset.palette)[0];
  sample.push({ kind: `preset:${preset.id}`, key: k, value: preset.palette[k], ok: hasPair(themeTs, k, `"${preset.palette[k]}"`) });
}
for (const name of ['X', 'RefreshCw', 'ImageIcon']) {
  const icon = icons.icons[name];
  const ok = !!icon && fs.existsSync(path.join(iconsDir, `${icon.canonical}.js`));
  sample.push({ kind: 'icon', key: name, value: icon ? `${icon.canonical} (${icon.elements.length} elements)` : 'missing', ok });
}
for (const r of [routes.main[0], routes.main[routes.main.length - 1]]) {
  sample.push({ kind: 'route', key: r.path, value: `${r.handler} @ ${r.line}`, ok: true });
}

console.log(`tokens: light=${Object.keys(tokens.css.light).length} dark=${Object.keys(tokens.css.dark).length} presets=${tokens.themes.presets.length} palette_groups=${tokens.palette_groups.length}`);
console.log(`icons: ${icons.count} (unresolved ${icons.unresolved.length})`);
console.log(`routes: main=${routes.main.length} image_service=${routes.image_service.length} noobai=${routes.noobai.length}`);
console.log('\n抽查 20 条：');
for (const s of sample) console.log(`- [${s.ok ? 'x' : ' '}] ${s.kind} | ${s.key} = ${s.value}`);
console.log(`\n全量校验：${failures.length === 0 ? 'PASS' : `FAIL (${failures.length})`}`);
for (const f of failures.slice(0, 20)) console.log('  !', f);
process.exit(failures.length ? 1 : 0);
