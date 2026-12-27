#!/usr/bin/env python3
"""截图对比（S0.6 验收脚本）：比较基线截图与 Rust 截图，输出指标 + 差异热图 + 并排图。

用法：
  python scripts/compare-screenshots.py --base docs/baseline/default.png --cand .scratch/shots/shell-light.png \
      --out .scratch/compare [--threshold 30] [--max-diff 25]

输出：
  - 终端：整体平均绝对差、>threshold 像素占比、四个区域（sidebar/topbar/workspace/output）分项
  - <out>/diff-heat.png（红=差异，绿/蓝=两图亮度）
  - <out>/side-by-side.png（上=基线，下=候选）
退出码：0 表示平均差 <= max-diff 且差异像素占比 <= 20%；否则 1（仅提示，不阻塞人工评审）。
"""
import argparse
import os
import sys

from PIL import Image
import numpy as np

REGIONS = {
    "sidebar": (0.0, 0.0, 0.21, 1.0),
    "topbar": (0.21, 0.0, 1.0, 0.09),
    "workspace": (0.21, 0.09, 0.79, 0.78),
    "output": (0.21, 0.78, 1.0, 1.0),
}


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--base", required=True)
    parser.add_argument("--cand", required=True)
    parser.add_argument("--out", default=".scratch/compare")
    parser.add_argument("--threshold", type=int, default=30)
    parser.add_argument("--max-diff", type=float, default=25.0)
    args = parser.parse_args()

    base = Image.open(args.base).convert("RGB")
    cand = Image.open(args.cand).convert("RGB")
    if base.size != cand.size:
        print(f"[warn] 尺寸不同 base={base.size} cand={cand.size}，候选缩放到基线尺寸")
        cand = cand.resize(base.size)

    na = np.asarray(base, dtype=np.int16)
    nb = np.asarray(cand, dtype=np.int16)
    diff = np.abs(na - nb)
    max_channel = diff.max(axis=2)
    mean_diff = float(diff.mean())
    pct = float((max_channel > args.threshold).mean() * 100.0)

    print(f"base={args.base} cand={args.cand} size={base.size}")
    print(f"mean_abs_diff={mean_diff:.2f} pct_pixels>{args.threshold}={pct:.1f}%")
    h, w, _ = na.shape
    for name, (x0, y0, x1, y1) in REGIONS.items():
        d = diff[int(y0 * h):int(y1 * h), int(x0 * w):int(x1 * w)]
        if d.size == 0:
            continue
        print(
            f"  {name:10s} mean={d.mean():.2f} pct>{args.threshold}={((d.max(axis=2) > args.threshold).mean() * 100):.1f}%"
        )

    os.makedirs(args.out, exist_ok=True)
    heat = np.zeros_like(na, dtype=np.uint8)
    heat[..., 0] = np.clip(max_channel * 4, 0, 255)
    heat[..., 1] = (na.mean(axis=2) * 0.25).astype(np.uint8)
    heat[..., 2] = (nb.mean(axis=2) * 0.25).astype(np.uint8)
    Image.fromarray(heat).save(os.path.join(args.out, "diff-heat.png"))

    side = Image.new("RGB", (base.width, base.height * 2))
    side.paste(base, (0, 0))
    side.paste(cand, (0, base.height))
    side.save(os.path.join(args.out, "side-by-side.png"))
    print(f"wrote {args.out}/diff-heat.png, {args.out}/side-by-side.png")

    ok = mean_diff <= args.max_diff and pct <= 20.0
    print("result:", "PASS" if ok else "REVIEW")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
