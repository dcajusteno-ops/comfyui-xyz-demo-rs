// S0.3 契约抽取：从源项目（只读）抽取 CSS 令牌 / 主题 / Lucide 图标 / Go 路由，
// 生成机器可读的 assets/tokens.json、assets/icons.json、assets/routes.json。
// 用法：node scripts/extract-contracts.mjs（源项目路径可用环境变量 XYZ_SRC 覆盖）
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(__dirname, '..');
const srcRoot = process.env.XYZ_SRC || 'F:/demo/comfyui-xyz-demo/desktop-source';
const assetsDir = path.join(root, 'assets');
fs.mkdirSync(assetsDir, { recursive: true });

const read = (rel) => fs.readFileSync(path.join(srcRoot, rel), 'utf8');
const relSrc = (p) => path.relative(srcRoot, p).replace(/\\/g, '/');

/* ------------------------------------------------------------------ *
 * 1. CSS 令牌（src/styles.css）
 * ------------------------------------------------------------------ */

function scanBlocks(css) {
  const blocks = [];
  let i = 0;
  let depth = 0;
  let preludeStart = 0;
  let prelude = '';
  let bodyStart = 0;
  while (i < css.length) {
    const ch = css[i];
    if (ch === '/' && css[i + 1] === '*') {
      const end = css.indexOf('*/', i + 2);
      i = end < 0 ? css.length : end + 2;
      if (depth === 0) preludeStart = i;
      continue;
    }
    if (ch === '{') {
      if (depth === 0) {
        prelude = css.slice(preludeStart, i).trim();
        bodyStart = i + 1;
      }
      depth++;
    } else if (ch === '}') {
      depth--;
      if (depth === 0) {
        blocks.push({ prelude, body: css.slice(bodyStart, i) });
        preludeStart = i + 1;
      }
    } else if (ch === ';' && depth === 0) {
      preludeStart = i + 1;
    }
    i++;
  }
  return blocks;
}

function parseDecls(body) {
  const out = {};
  const clean = body.replace(/\/\*[\s\S]*?\*\//g, '');
  for (const part of clean.split(';')) {
    const m = part.match(/^\s*(--[a-zA-Z0-9-]+)\s*:\s*([\s\S]+?)\s*$/);
    if (m) out[m[1]] = m[2].replace(/\s+/g, ' ').trim();
  }
  return out;
}

const css = read('src/styles.css');
const topBlocks = scanBlocks(css);
const light = {};
const dark = {};
const scoped = [];
const keyframes = [];
let backdropFilterUses = 0;
let fontFamily = '';

function walkBlocks(blocks, prefix = '') {
  for (const b of blocks) {
    const prelude = b.prelude.trim();
    if (prelude.startsWith('@keyframes')) {
      keyframes.push(prelude.replace(/^@keyframes\s+/, '').trim());
      continue;
    }
    if (prelude.startsWith('@media') || prelude.startsWith('@supports')) {
      walkBlocks(scanBlocks(b.body), `${prefix}${prelude} `);
      continue;
    }
    const vars = parseDecls(b.body);
    const keys = Object.keys(vars);
    if (prelude === ':root') {
      Object.assign(light, vars);
      const ff = b.body.match(/font-family\s*:\s*([^;]+);/);
      if (ff) fontFamily = ff[1].trim();
    } else if (prelude === '.dark') {
      Object.assign(dark, vars);
    } else if (keys.length) {
      scoped.push({ selector: `${prefix}${prelude}`, vars });
    }
  }
}
walkBlocks(topBlocks);
backdropFilterUses = (css.match(/backdrop-filter\s*:/g) || []).length;

/* ------------------------------------------------------------------ *
 * 2. 主题（src/lib/theme.ts）
 * ------------------------------------------------------------------ */

const themeTs = read('src/lib/theme.ts');

function matchBracket(text, openIndex, open = '{', close = '}') {
  let depth = 0;
  for (let i = openIndex; i < text.length; i++) {
    const ch = text[i];
    if (ch === '"' || ch === "'" || ch === '`') {
      const quote = ch;
      i++;
      while (i < text.length && text[i] !== quote) {
        if (text[i] === '\\') i++;
        i++;
      }
      continue;
    }
    if (ch === open) depth++;
    else if (ch === close) {
      depth--;
      if (depth === 0) return i;
    }
  }
  return -1;
}

function parsePairs(body) {
  const out = {};
  const re = /"?([a-zA-Z0-9_-]+)"?\s*:\s*"([^"]*)"/g;
  let m;
  while ((m = re.exec(body))) out[m[1]] = m[2];
  return out;
}

function extractObjectAfter(text, marker) {
  const idx = text.indexOf(marker);
  if (idx < 0) return null;
  const open = text.indexOf('{', idx);
  if (open < 0) return null;
  const close = matchBracket(text, open);
  if (close < 0) return null;
  return text.slice(open + 1, close);
}

const baseFallbackBody = extractObjectAfter(themeTs, 'export const BASE_FALLBACK');
const baseFallback = { light: {}, dark: {} };
if (baseFallbackBody) {
  const lightBody = extractObjectAfter(baseFallbackBody, 'light:');
  const darkBody = extractObjectAfter(baseFallbackBody, 'dark:');
  if (lightBody) baseFallback.light = parsePairs(lightBody);
  if (darkBody) baseFallback.dark = parsePairs(darkBody);
}

const presets = [];
{
  const re = /theme\("([^"]+)",\s*"([^"]+)",\s*"(light|dark)",\s*\{([\s\S]*?)\},\s*PRESET\)/g;
  let m;
  while ((m = re.exec(themeTs))) {
    presets.push({ id: m[1], name: m[2], base: m[3], palette: parsePairs(m[4]) });
  }
}

function parsePaletteGroups(section) {
  const groups = [];
  const idRe = /id:\s*"([^"]+)",\s*label:\s*"([^"]+)",\s*tokens:\s*\[/g;
  let m;
  while ((m = idRe.exec(section))) {
    const open = section.indexOf('[', m.index + m[0].length - 1);
    const close = matchBracket(section, open, '[', ']');
    if (close < 0) continue;
    const content = section.slice(open + 1, close);
    const tokens = [];
    const tokenRe = /token:\s*"([^"]+)"/g;
    const mapRe = /\[([^\]]*)\]\.map\(/g;
    const hits = [];
    let t;
    while ((t = tokenRe.exec(content))) hits.push({ at: t.index, name: t[1] });
    while ((t = mapRe.exec(content))) {
      const names = [...t[1].matchAll(/"([^"]+)"/g)].map((x) => x[1]);
      for (const name of names) hits.push({ at: t.index, name });
    }
    const bare = content.replace(/\{[^{}]*\}/g, '');
    for (const b of bare.matchAll(/"([^"]+)"/g)) hits.push({ at: b.index, name: b[1] });
    hits.sort((a, b) => a.at - b.at);
    for (const h of hits) if (!tokens.includes(h.name)) tokens.push(h.name);
    groups.push({ id: m[1], label: m[2], tokens });
  }
  return groups;
}

const paletteGroups = parsePaletteGroups(
  themeTs.slice(
    themeTs.indexOf('export const PALETTE_GROUPS'),
    themeTs.indexOf('export const ALL_PALETTE_GROUPS'),
  ),
);

function extractConst(name) {
  const re = new RegExp(`(?:export\\s+)?const\\s+${name}\\s*(?::[^=]+)?=\\s*([\\s\\S]*?);`);
  const m = themeTs.match(re);
  return m ? m[1].trim() : null;
}

const wallpaper = {
  default_surface_alpha: Number(extractConst('DEFAULT_SURFACE_ALPHA')),
  default_dim: Number(extractConst('DEFAULT_WALLPAPER_DIM')),
  glass_factor: Number(extractConst('WALLPAPER_GLASS_FACTOR')),
  surface_tokens: JSON.parse(
    (extractConst('WALLPAPER_SURFACE_TOKENS') || '[]')
      .replace(/as const/, '')
      .replace(/,\s*\]/, ']')
      .replace(/'/g, '"'),
  ),
  page_var: JSON.parse(extractConst('WALLPAPER_PAGE_VAR') || 'null'),
  base_var: JSON.parse(extractConst('WALLPAPER_BASE_VAR') || 'null'),
  ref_re: extractConst('WALLPAPER_REF_RE'),
  route_prefix: JSON.parse(extractConst('WALLPAPER_ROUTE_PREFIX') || 'null'),
};

const tokens = {
  generated_by: 'scripts/extract-contracts.mjs',
  source: 'F:/demo/comfyui-xyz-demo/desktop-source/src/styles.css + src/lib/theme.ts',
  css: {
    font_family: fontFamily,
    light,
    dark,
    scoped,
    keyframes,
    backdrop_filter_uses: backdropFilterUses,
    counts: {
      light_vars: Object.keys(light).length,
      dark_vars: Object.keys(dark).length,
      scoped_blocks: scoped.length,
      keyframes: keyframes.length,
    },
  },
  themes: {
    base_fallback: baseFallback,
    presets,
  },
  palette_groups: paletteGroups,
  wallpaper,
};
fs.writeFileSync(path.join(assetsDir, 'tokens.json'), JSON.stringify(tokens, null, 2) + '\n');

/* ------------------------------------------------------------------ *
 * 3. Lucide 图标（src 下 ts/tsx 的 import + node_modules/lucide-react）
 * ------------------------------------------------------------------ */

function walkFiles(dir, exts, out = []) {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, entry.name);
    if (entry.isDirectory()) walkFiles(p, exts, out);
    else if (exts.some((e) => entry.name.endsWith(e))) out.push(p);
  }
  return out;
}

const srcFiles = walkFiles(path.join(srcRoot, 'src'), ['.ts', '.tsx']);
const iconImports = new Map(); // PascalName -> Set(relFile)
const importRe = /import\s+(?:type\s+)?\{([^{}]*)\}\s*from\s*["']lucide-react["']/g;
for (const file of srcFiles) {
  const text = fs.readFileSync(file, 'utf8');
  let m;
  while ((m = importRe.exec(text))) {
    for (const raw of m[1].split(',')) {
      const spec = raw.trim();
      if (!spec || spec.startsWith('type ')) continue;
      const name = spec.split(/\s+as\s+/)[0].trim();
      if (!name || name === 'LucideIcon') continue;
      if (!iconImports.has(name)) iconImports.set(name, new Set());
      iconImports.get(name).add(relSrc(file));
    }
  }
}

// 原生 UI（egui）额外用到的图标（React 源未引用）：明暗切换、错误 toast 等
for (const name of [
  'Sun',
  'Moon',
  'XCircle',
  'CircleX',
  'CircleCheck',
  'SquarePen',
  'PanelLeftClose',
  'PanelLeftOpen',
]) {
  if (!iconImports.has(name)) iconImports.set(name, new Set(['native-ui']));
}

function pascalToKebab(name) {
  return name
    .replace(/([A-Z]+)([A-Z][a-z])/g, '$1-$2')
    .replace(/([a-z0-9])([A-Z])/g, '$1-$2')
    .replace(/([A-Za-z])(\d)/g, '$1-$2')
    .toLowerCase();
}

const lucidePkg = JSON.parse(
  fs.readFileSync(path.join(srcRoot, 'node_modules/lucide-react/package.json'), 'utf8'),
);
const iconsDir = path.join(srcRoot, 'node_modules/lucide-react/dist/esm/icons');

// lucide-react 的入口文件导出别名（如 ImageIcon → image.js、LucideImage → image.js）
const aliasToFile = new Map();
{
  const indexText = fs.readFileSync(
    path.join(srcRoot, 'node_modules/lucide-react/dist/esm/lucide-react.js'),
    'utf8',
  );
  const re = /export\s*\{([^}]*)\}\s*from\s*['"]\.\/icons\/([^'"]+)['"]/g;
  let m;
  while ((m = re.exec(indexText))) {
    for (const part of m[1].split(',')) {
      const mm = part.trim().match(/^default\s+as\s+(\w+)$/);
      if (mm) aliasToFile.set(mm[1], m[2]);
    }
  }
}

function resolveIconFile(kebab, pascalName) {
  const aliasFile = aliasToFile.get(pascalName);
  let file = path.join(iconsDir, aliasFile || `${kebab}.js`);
  for (let hop = 0; hop < 4; hop++) {
    if (!fs.existsSync(file)) return null;
    const text = fs.readFileSync(file, 'utf8');
    const reexport = text.match(/export\s*\{\s*default\s*\}\s*from\s*['"]\.\/([^'"]+)['"]/);
    if (reexport) {
      file = path.join(iconsDir, reexport[1]);
      continue;
    }
    return { file, text };
  }
  return null;
}

function parseIconNode(text) {
  const idx = text.indexOf('const __iconNode =');
  if (idx < 0) return null;
  const open = text.indexOf('[', idx);
  const close = matchBracket(text, open, '[', ']');
  if (close < 0) return null;
  const body = text.slice(open + 1, close);
  const elements = [];
  const entryRe = /\[\s*"([a-z]+)"\s*,\s*\{([^}]*)\}\s*\]/g;
  let m;
  while ((m = entryRe.exec(body))) {
    const attrs = {};
    const attrRe = /([a-zA-Z-]+)\s*:\s*"([^"]*)"/g;
    let a;
    while ((a = attrRe.exec(m[2]))) {
      if (a[1] === 'key') continue;
      attrs[a[1]] = a[2];
    }
    elements.push({ tag: m[1], attrs });
  }
  const canonical = text.match(/createLucideIcon\("([^"]+)"/);
  return { canonical: canonical ? canonical[1] : null, elements };
}

const icons = {};
const unresolved = [];
for (const [name, files] of [...iconImports.entries()].sort((a, b) => a[0].localeCompare(b[0]))) {
  const kebab = pascalToKebab(name);
  const resolved = resolveIconFile(kebab, name);
  if (!resolved) {
    unresolved.push({ name, kebab });
    continue;
  }
  const node = parseIconNode(resolved.text);
  if (!node || !node.elements.length) {
    unresolved.push({ name, kebab, reason: 'no __iconNode' });
    continue;
  }
  icons[name] = {
    canonical: node.canonical || kebab,
    elements: node.elements,
    used_by: [...files].sort(),
  };
}

const iconsJson = {
  generated_by: 'scripts/extract-contracts.mjs',
  source: `lucide-react@${lucidePkg.version} (ISC)`,
  count: Object.keys(icons).length,
  unresolved,
  icons,
};
fs.writeFileSync(path.join(assetsDir, 'icons.json'), JSON.stringify(iconsJson, null, 2) + '\n');

/* ------------------------------------------------------------------ *
 * 4. Go 路由（main.go / internal/api/imagemgr_service.go / internal/noobai/server.go）
 * ------------------------------------------------------------------ */

const routeConsts = {
  'api.ImageRoutePrefix': '/xyz/images',
  'api.AnimaImageRoute': '/xyz/anima/image',
  'api.WallpaperRoutePrefix': '/xyz/theme/wallpaper',
};

function extractRoutes(relFile) {
  const text = read(relFile);
  const out = [];
  const re = /mux\.Handle(?:Func)?\(\s*([^,]+?)\s*,\s*(.+?)(?:\)\s*$|\s*\{\s*$)/gm;
  let m;
  while ((m = re.exec(text))) {
    let p = m[1].trim();
    for (const [k, v] of Object.entries(routeConsts)) {
      if (p === k) p = `"${v}"`;
      else if (p.startsWith(`${k}+`)) p = `"${v}" + ${p.slice(k.length + 1)}`;
    }
    const line = text.slice(0, m.index).split('\n').length;
    out.push({ path: p, handler: m[2].trim(), line });
  }
  return out;
}

const routes = {
  generated_by: 'scripts/extract-contracts.mjs',
  source: 'desktop-source/main.go + internal/api/imagemgr_service.go + internal/noobai/server.go',
  main: extractRoutes('main.go'),
  image_service: extractRoutes('internal/api/imagemgr_service.go'),
  noobai: extractRoutes('internal/noobai/server.go'),
};
fs.writeFileSync(path.join(assetsDir, 'routes.json'), JSON.stringify(routes, null, 2) + '\n');

/* ------------------------------------------------------------------ *
 * 5. 汇总
 * ------------------------------------------------------------------ */

console.log('tokens.json:', JSON.stringify(tokens.css.counts), 'presets:', presets.length, 'palette groups:', paletteGroups.length);
console.log('icons.json:', iconsJson.count, 'icons; unresolved:', unresolved.length, unresolved.map((u) => u.name).join(', '));
console.log('routes.json: main', routes.main.length, 'image_service', routes.image_service.length, 'noobai', routes.noobai.length);
