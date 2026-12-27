// S0.6 parity 对拍骨架：对比 Go 版与 Rust 版同一路由的状态码 / Content-Type / JSON 结构。
// 用法：node scripts/parity.mjs --go http://127.0.0.1:9988 --rust http://127.0.0.1:9123 [--out .scratch/parity/report.json]
// 说明：Rust 后端在 S1.0+ 落地后接入；S0.6 先用 Go vs Go 自检脚本验证本工具本身可用。
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(__dirname, '..');

function parseArgs(argv) {
  const out = {};
  for (let i = 0; i < argv.length; i++) {
    if (argv[i].startsWith('--')) {
      out[argv[i].slice(2)] = argv[i + 1];
      i++;
    }
  }
  return out;
}

const args = parseArgs(process.argv.slice(2));
const goBase = (args.go || '').replace(/\/$/, '');
const rustBase = (args.rust || '').replace(/\/$/, '');
if (!goBase || !rustBase) {
  console.error('用法：node scripts/parity.mjs --go <url> --rust <url> [--out <file>]');
  process.exit(2);
}
const outFile = args.out || path.join(root, '.scratch', 'parity', 'report.json');

// 只读、无副作用的 GET 路由（写接口在 S1.x 用独立用例覆盖）
const ENDPOINTS = [
  ['GET', '/api/ui-state'],
  ['GET', '/api/notes'],
  ['GET', '/api/prompts'],
  ['GET', '/xyz/wildcards'],
  ['GET', '/xyz/fs/folders'],
  ['GET', '/xyz/theme/wallpaper'],
  ['GET', '/xyz/window/appearance'],
  ['GET', '/xyz/launcher'],
  ['GET', '/xyz/images/config'],
  ['GET', '/xyz/images/service'],
  ['GET', '/xyz/example-images/status'],
  ['GET', '/api/mobile/info'],
  ['GET', '/api/mobile/tasks'],
  ['GET', '/api/mobile/gen'],
  ['GET', '/xyz/noobai/service'],
  ['GET', '/comfy/system_stats'],
  ['GET', '/'],
];

// 易变字段：时间戳 / revision / 端口 / 路径等，比较时归一化
const VOLATILE_KEYS = new Set([
  'revision',
  'timestamp',
  'time',
  'updatedAt',
  'createdAt',
  'port',
  'url',
  'baseUrl',
  'serviceUrl',
  'pid',
  'uptime',
  'startedAt',
  'ram_free',
  'vram_free',
  'torch_vram_free',
]);

function normalize(value, key = '') {
  if (Array.isArray(value)) return value.map((v) => normalize(v));
  if (value && typeof value === 'object') {
    const out = {};
    for (const k of Object.keys(value).sort()) {
      if (VOLATILE_KEYS.has(k)) {
        out[k] = '<volatile>';
      } else {
        out[k] = normalize(value[k], k);
      }
    }
    return out;
  }
  if (typeof value === 'string' && /^https?:\/\/(127\.0\.0\.1|localhost):\d+/.test(value)) {
    return value.replace(/:\d+/, ':<port>');
  }
  return value;
}

async function probe(base, method, route) {
  try {
    const res = await fetch(base + route, { method, redirect: 'manual' });
    const text = await res.text();
    let json = null;
    try {
      json = JSON.parse(text);
    } catch {
      // 非 JSON（静态页/图片）
    }
    return {
      status: res.status,
      contentType: (res.headers.get('content-type') || '').split(';')[0].trim(),
      json: json === null ? null : normalize(json),
      textLength: text.length,
    };
  } catch (error) {
    return { error: String(error) };
  }
}

function diff(a, b, pathStr = '') {
  const diffs = [];
  if (a === b) return diffs;
  if (typeof a !== typeof b || a === null || b === null || typeof a !== 'object') {
    diffs.push({ path: pathStr || '$', go: a, rust: b });
    return diffs;
  }
  if (Array.isArray(a) !== Array.isArray(b)) {
    diffs.push({ path: pathStr || '$', go: `array(${a.length})`, rust: `array(${b.length})` });
    return diffs;
  }
  if (Array.isArray(a)) {
    const len = Math.max(a.length, b.length);
    for (let i = 0; i < len; i++) {
      if (i >= a.length || i >= b.length) {
        diffs.push({ path: `${pathStr}[${i}]`, go: a[i], rust: b[i] });
      } else {
        diffs.push(...diff(a[i], b[i], `${pathStr}[${i}]`));
      }
    }
    return diffs;
  }
  const keys = new Set([...Object.keys(a), ...Object.keys(b)]);
  for (const k of [...keys].sort()) {
    if (!(k in a) || !(k in b)) {
      diffs.push({ path: `${pathStr}.${k}`, go: a[k], rust: b[k] });
    } else {
      diffs.push(...diff(a[k], b[k], `${pathStr}.${k}`));
    }
  }
  return diffs;
}

const results = [];
let failed = 0;
for (const [method, route] of ENDPOINTS) {
  const [go, rust] = await Promise.all([probe(goBase, method, route), probe(rustBase, method, route)]);
  const issues = [];
  if (go.error || rust.error) {
    if (go.error !== rust.error) issues.push({ path: '$error', go: go.error, rust: rust.error });
  } else {
    if (go.status !== rust.status) issues.push({ path: '$status', go: go.status, rust: rust.status });
    if (go.contentType !== rust.contentType) {
      issues.push({ path: '$contentType', go: go.contentType, rust: rust.contentType });
    }
    if (go.json !== null || rust.json !== null) {
      issues.push(...diff(go.json, rust.json));
    }
  }
  const ok = issues.length === 0;
  if (!ok) failed++;
  results.push({ method, route, ok, go, rust, issues: issues.slice(0, 20) });
  console.log(`${ok ? 'OK  ' : 'DIFF'} ${method} ${route}  go=${go.status ?? go.error} rust=${rust.status ?? rust.error}${ok ? '' : `  (${issues.length} diffs)`}`);
}

fs.mkdirSync(path.dirname(outFile), { recursive: true });
fs.writeFileSync(outFile, JSON.stringify({ go: goBase, rust: rustBase, total: results.length, failed, results }, null, 2));
console.log(`\n${results.length - failed}/${results.length} 路由一致；报告：${outFile}`);
process.exit(failed ? 1 : 0);
