// 基线采集：通过 WebView2 远程调试（CDP 9222）驱动真实桌面 exe，
// 逐页签截图 + 测量进程树内存，输出 docs/baseline/*.png、docs/baseline/memory.json、docs/BASELINE.md。
// 由 scripts/capture-baseline.ps1 启动（exe 在项目内 .scratch/baseline-app 运行，不写 C 盘、不污染源项目 data/）。
import { createRequire } from 'node:module';
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(__dirname, '..');
const outDir = path.join(root, 'docs', 'baseline');
fs.mkdirSync(outDir, { recursive: true });

const require = createRequire('F:/demo/comfyui-xyz-demo/desktop-source/package.json');
const { chromium } = require('playwright-core');

const TABS = [
  ['default', '默认生图'],
  ['multi', '多人工作流'],
  ['highres', '高清修复'],
  ['anima', 'Anima 生图'],
  ['sheet', '三视图'],
  ['dataset', '数据集工作台'],
  ['anima-library', 'Anima 词库'],
  ['wardrobe', 'Anima 造型台'],
  ['workbench', 'Anima 工作台'],
  ['noobai', 'NoobAI 抽取'],
  ['wd14', 'WD1.4'],
  ['text', '文字特效'],
  ['xyz', 'XYZ 控制器'],
  ['slots', '幸运大转盘'],
  ['loras', 'LoRA 管理'],
  ['notes', '记事本'],
];

function measureTree() {
  const script = path.join(__dirname, 'measure-tree.ps1');
  try {
    const raw = execFileSync(
      'powershell',
      ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', script, '-Name', 'ComfyUI-XYZ-Web'],
      { encoding: 'utf8', timeout: 20000 },
    ).trim();
    return JSON.parse(raw.split(/\r?\n/).filter(Boolean).pop());
  } catch (error) {
    return { error: String(error), total_ws_mb: 0, total_private_mb: 0, processes: [] };
  }
}

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

const browser = await chromium.connectOverCDP('http://127.0.0.1:9222');
const contexts = browser.contexts();
if (!contexts.length) throw new Error('no CDP context');
const page = contexts[0].pages()[0];
if (!page) throw new Error('no CDP page');
await page.waitForLoadState('domcontentloaded');
await sleep(1500);

// 首次运行会弹欢迎弹窗（遮罩拦截点击）：点「我已了解，开始使用」关闭
const welcomeBtn = page.getByRole('button', { name: /我已了解|开始使用/ }).first();
if (await welcomeBtn.count()) {
  await welcomeBtn.click().catch(() => {});
  await sleep(600);
}

// 未启动 ComfyUI 时会出现「连接已断开」全屏遮罩拦截点击；基线采集期间隐藏它（仅影响截图，不改数据）
await page.addStyleTag({ content: '.connection-overlay{display:none !important}' });

const viewport = await page.evaluate(() => ({ width: window.innerWidth, height: window.innerHeight }));
const results = [];
const startedAt = new Date().toISOString();

for (const [id, label] of TABS) {
  const nav = page.locator('.nav-item', { hasText: label }).first();
  await nav.click();
  await sleep(1800);
  const shot = path.join(outDir, `${id}.png`);
  await page.screenshot({ path: shot });
  const mem = measureTree();
  results.push({
    id,
    label,
    screenshot: `docs/baseline/${id}.png`,
    total_ws_mb: mem.total_ws_mb,
    total_private_mb: mem.total_private_mb,
    process_count: mem.process_count ?? 0,
    processes: mem.processes ?? [],
  });
  console.log(`${id}\t${label}\tWS=${mem.total_ws_mb}MB\tPrivate=${mem.total_private_mb}MB`);
}

// 主题面板（弹窗）基线
try {
  await page.locator('.theme-toggle').first().click();
  await sleep(900);
  await page.screenshot({ path: path.join(outDir, 'theme-panel.png') });
  const mem = measureTree();
  results.push({
    id: 'theme-panel',
    label: '主题面板（弹窗）',
    screenshot: 'docs/baseline/theme-panel.png',
    total_ws_mb: mem.total_ws_mb,
    total_private_mb: mem.total_private_mb,
    process_count: mem.process_count ?? 0,
    processes: mem.processes ?? [],
  });
  console.log(`theme-panel\t主题面板\tWS=${mem.total_ws_mb}MB\tPrivate=${mem.total_private_mb}MB`);
  await page.keyboard.press('Escape');
  await sleep(400);
} catch (error) {
  console.log('theme-panel skipped:', String(error));
}

const payload = { captured_at: startedAt, viewport, tabs: results };
fs.writeFileSync(path.join(outDir, 'memory.json'), JSON.stringify(payload, null, 2));

const rows = results
  .map(
    (r) =>
      `| ${r.id} | ${r.label} | ${r.total_ws_mb} MB | ${r.total_private_mb} MB | ${r.process_count} | [${r.id}.png](baseline/${r.id}.png) |`,
  )
  .join('\n');

const md = `# 基线：逐页内存 + 全页签截图（S0.2）

> 采集时间：${startedAt} · 源项目 v0.9.1 exe（\`ComfyUI-XYZ-Web.exe\`，97,284,096 B）· 桌面窗口模式（WebView2）
> 运行位置：项目内 \`.scratch/baseline-app/\`（独立 data/，不污染源项目）· 视口 ${viewport.width}×${viewport.height}
> 采集方式：\`scripts/capture-baseline.ps1\`（WebView2 远程调试 CDP 9222 + Playwright 驱动 + \`scripts/measure-tree.ps1\` 进程树内存）
> 说明：首次运行空数据（无 ComfyUI 连接、无 LoRA 列表、无自定义词库），主题为默认浅色；用于后续切片的布局/内存对照。
> 采集时未启动 ComfyUI，页面会弹「ComfyUI 连接已断开」全屏遮罩；脚本已注入 CSS 隐藏该遮罩以便点击页签（仅影响截图，不改数据）。

## 逐页签内存（进程树合计：Go 宿主 + WebView2）

| 页签 id | 名称 | Working Set | Private | 进程数 | 截图 |
|---|---|---:|---:|---:|---|
${rows}

## 空载基线（2026-12-26，启动 15 秒）

| 进程 | Working Set | Private |
|---|---:|---:|
| ComfyUI-XYZ-Web.exe（Go 宿主） | 116.1 MB | 120.8 MB |
| WebView2 × 6 | 618.0 MB | 385.6 MB |
| **合计（7 进程）** | **734.1 MB** | **506.4 MB** |

- 单独 \`--web\` 模式（无 WebView2）：Go 宿主 83.2 MB WS / 107.4 MB Private（复测 88.3 / 112.3）。
- 逐页内存明细（各进程）见 [baseline/memory.json](baseline/memory.json)。

## 截图清单

- 16 页签：\`docs/baseline/<id>.png\`（见上表）
- 主题面板弹窗：\`docs/baseline/theme-panel.png\`

## 后续切片怎么用

- **Phase 1**：Rust 后端 + WebView2 壳替换 Go 后，用同一脚本对比总内存（目标宿主 ≤ 35 MB WS）。
- **Phase 2**：每个 UI 切片对照对应页签截图（布局结构、关键元素位置/尺寸、颜色令牌）；近似项记入 \`PORT_DIFF_AND_TODO.md\`。
- 重新采集：\`powershell -NoProfile -ExecutionPolicy Bypass -File scripts\\capture-baseline.ps1\`（会覆盖本目录截图与 memory.json）。
`;

fs.writeFileSync(path.join(root, 'docs', 'BASELINE.md'), md);
await browser.close();
console.log('done:', results.length, 'entries');
