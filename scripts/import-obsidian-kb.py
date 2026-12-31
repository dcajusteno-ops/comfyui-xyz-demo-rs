#!/usr/bin/env python3
"""Import unified prompt knowledge base from comfyui-Obsidian into comfyui-xyz-demo-rs.

Read-only on the Obsidian vault (default: F:\\demo\\comfyui-Obsidian).
All writes stay inside this repository:
  - assets/dist/data/prompt-library/all_prompts_merged.cleaned.json
  - assets/dist/data/prompt-library/manifest.cleaned.json
  - data/prompts_state.json   (deduped customEntries + remapped favs/recents + merged templates)
  - data/wildcards/*.txt & data/wildcards_state.json
  - data/notes.json           (merged, keeping project-only notes)
  - data/ui-state.json        (append unified KB categories to comfyui_xyz_wheel sectors)
  - .scratch/kb-backup-<ts>/  (backup of overwritten files)

Standard library only.
"""

from __future__ import annotations

import argparse
import datetime as dt
import json
import re
import shutil
import sys
from collections import Counter
from pathlib import Path
from typing import Any

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
if hasattr(sys.stderr, "reconfigure"):
    sys.stderr.reconfigure(encoding="utf-8", errors="replace")

DEFAULT_VAULT = Path(r"F:\demo\comfyui-Obsidian")
FAV_TRUE = {"1", "true", "yes", "y", "★", "⭐", "是", "x"}
WILDCARD_NAMES = ("styles", "lighting", "camera", "quality")
RECENTS_LIMIT = 100
BODY_LIMIT_BYTES = 2 * 1024 * 1024

# Curated display order for the unified KB (matching _汇总总览.md, keeping R18/negative last).
# Any category not listed here is sorted after known ones and before R18/负向提示词.
CATEGORY_ORDER: list[str] = [
    "手动新增",
    "人物与角色",
    "服装与鞋袜",
    "发型与身体",
    "表情与五官",
    "动作与姿势",
    "物品与配饰",
    "环境与场景",
    "光影与色彩",
    "构图与镜头",
    "画风与画师",
    "质量与后期",
    "动物与怪物",
    "模板与分享",
    "其他",
    "负向提示词",
    "R18",
    "Emoji表情",
]
_CATEGORY_RANK: dict[str, int] = {name: idx for idx, name in enumerate(CATEGORY_ORDER)}

# Unified Obsidian category names added alongside legacy names so the Lucky Wheel
# works seamlessly with both the old 79-category dict and the 18-category unified KB.
WHEEL_SECTOR_KB_CATS: dict[str, list[str]] = {
    "character": ["人物与角色", "发型与身体"],
    "clothing": ["服装与鞋袜"],
    "accessory": ["物品与配饰"],
    "action": ["动作与姿势"],
    "expression": ["表情与五官"],
    "scene": ["环境与场景"],
    "style": ["画风与画师"],
    "lighting": ["光影与色彩", "构图与镜头"],
    "prop": ["物品与配饰"],
    "pose": ["动作与姿势", "构图与镜头"],
}


def repo_root() -> Path:
    return Path(__file__).resolve().parent.parent


def norm_key(text: str) -> str:
    return re.sub(r"[\s_]+", " ", text.strip().lower())


def parse_frontmatter(text: str) -> tuple[dict[str, Any], str]:
    if not text.startswith("---"):
        return {}, text
    lines = text.splitlines()
    end = None
    for i in range(1, len(lines)):
        if lines[i].strip() == "---":
            end = i
            break
    if end is None:
        return {}, text
    meta: dict[str, Any] = {}
    i = 1
    while i < end:
        line = lines[i]
        stripped = line.strip()
        if not stripped or stripped.startswith("#"):
            i += 1
            continue
        if ":" not in line:
            i += 1
            continue
        key, raw_val = line.split(":", 1)
        key = key.strip()
        val = raw_val.strip()
        if val == "":
            items: list[str] = []
            j = i + 1
            while j < end and lines[j].startswith((" ", "\t")) and lines[j].strip().startswith("- "):
                item = lines[j].strip()[2:].strip()
                items.append(unquote(item))
                j += 1
            meta[key] = items
            i = j
            continue
        meta[key] = unquote(val)
        i += 1
    body = "\n".join(lines[end + 1 :])
    return meta, body


def unquote(val: str) -> str:
    val = val.strip()
    if len(val) >= 2 and val[0] == '"' and val[-1] == '"':
        try:
            return str(json.loads(val))
        except json.JSONDecodeError:
            return val[1:-1]
    if len(val) >= 2 and val[0] == "'" and val[-1] == "'":
        return val[1:-1]
    return val


def split_md_row(line: str) -> list[str]:
    s = line.strip()
    if s.startswith("|"):
        s = s[1:]
    if s.endswith("|"):
        s = s[:-1]
    cells = re.split(r"(?<!\\)\|", s)
    return [c.strip().replace(r"\|", "|").replace("<br>", "\n") for c in cells]


def parse_table_md(path: Path) -> tuple[dict[str, Any], list[dict[str, str]]]:
    text = path.read_text(encoding="utf-8")
    meta, body = parse_frontmatter(text)
    lines = body.splitlines()
    hdr_idx = next((i for i, l in enumerate(lines) if l.strip().startswith("| id |")), -1)
    if hdr_idx < 0:
        return meta, []
    rows: list[dict[str, str]] = []
    for line in lines[hdr_idx + 2 :]:
        if not line.strip().startswith("|"):
            continue
        cells = split_md_row(line)
        if len(cells) < 7:
            continue
        rows.append(
            {
                "id": cells[0],
                "fav": cells[1],
                "source": cells[2],
                "subcategory": cells[3],
                "scope": cells[4],
                "text_en": cells[5],
                "text_zh": cells[6],
            }
        )
    return meta, rows


def infer_scope(category: str, raw_scope: str) -> str:
    scope = raw_scope.strip().lower()
    if category == "负向提示词":
        return "negative_default"
    if category == "R18":
        return "r18"
    return scope if scope else "default"


def category_sort_key(category: str) -> tuple[int, str]:
    return (_CATEGORY_RANK.get(category, _CATEGORY_RANK["其他"]), category)


def load_unified_kb(kb_dir: Path, *, include_emoji: bool = False) -> tuple[list[dict[str, str]], list[str]]:
    entries: list[dict[str, str]] = []
    seen_ids: set[str] = set()
    fav_ids: list[str] = []
    for md in sorted(kb_dir.glob("*.md")):
        if md.name.startswith("_"):
            continue
        meta, rows = parse_table_md(md)
        category = str(meta.get("category") or md.stem).strip() or md.stem
        if not include_emoji and category == "Emoji表情":
            continue
        for row in rows:
            rid = row["id"].strip()
            text_en = row["text_en"]
            if not rid or rid in seen_ids or not text_en.strip():
                continue
            seen_ids.add(rid)
            scope = infer_scope(category, row["scope"])
            entries.append(
                {
                    "id": rid,
                    "source": row["source"].strip() or "obsidian-kb",
                    "category": category,
                    "subcategory": row["subcategory"].strip(),
                    "scope": scope,
                    "text_en": text_en,
                    "text_zh": row["text_zh"],
                }
            )
            if row["fav"].strip().lower() in FAV_TRUE:
                fav_ids.append(rid)
    entries.sort(key=lambda e: category_sort_key(e["category"]))
    return entries, fav_ids


def load_mirror_entries(mirror_dir: Path) -> list[dict[str, str]]:
    if not mirror_dir.exists():
        return []
    out: list[dict[str, str]] = []
    for md in sorted(mirror_dir.glob("*.md")):
        if md.name == "收藏与最近.md":
            continue
        meta, rows = parse_table_md(md)
        category = str(meta.get("category") or md.stem).strip() or md.stem
        for row in rows:
            rid = row["id"].strip()
            if not rid:
                continue
            out.append(
                {
                    "id": rid,
                    "source": row["source"].strip() or "我的词库",
                    "category": category,
                    "subcategory": row["subcategory"].strip(),
                    "scope": infer_scope(category, row["scope"]),
                    "text_en": row["text_en"],
                    "text_zh": row["text_zh"],
                }
            )
    return out


def extract_fenced_section(body: str, heading: str) -> str:
    pattern = re.compile(
        rf"^##\s+{re.escape(heading)}\s*$([\s\S]*?)(?=^##\s+|\Z)",
        re.MULTILINE,
    )
    m = pattern.search(body)
    if not m:
        return ""
    section = m.group(1)
    fence = re.search(r"```[^\n]*\n([\s\S]*?)\n```", section)
    if fence:
        return fence.group(1).strip()
    return section.strip()


def load_templates(tpl_dir: Path) -> list[dict[str, str]]:
    if not tpl_dir.exists():
        return []
    templates: list[dict[str, str]] = []
    for md in sorted(tpl_dir.glob("*.md")):
        if md.name.startswith("_"):
            continue
        text = md.read_text(encoding="utf-8")
        meta, body = parse_frontmatter(text)
        tid = str(meta.get("id") or f"tpl-{md.stem}").strip()
        name = str(meta.get("name") or md.stem).strip()
        category = str(meta.get("category") or "").strip()
        positive = extract_fenced_section(body, "正向提示词")
        negative = extract_fenced_section(body, "负向提示词")
        templates.append(
            {
                "id": tid,
                "name": name,
                "category": category,
                "positive": positive,
                "negative": negative,
            }
        )
    return templates


def load_wildcards(wc_dir: Path) -> dict[str, tuple[str, int]]:
    out: dict[str, tuple[str, int]] = {}
    if not wc_dir.exists():
        return out
    for name in WILDCARD_NAMES:
        md = wc_dir / f"{name}.md"
        if not md.exists():
            continue
        meta, body = parse_frontmatter(md.read_text(encoding="utf-8"))
        # Preserve comment header lines (e.g. "# 画风词库（用于 __styles__）") verbatim to match data/wildcards/*.txt
        content = body.strip("\r\n").replace("\r\n", "\n")
        rev_raw = meta.get("revision", 0)
        try:
            rev = int(str(rev_raw).strip())
        except ValueError:
            rev = 0
        out[name] = (content, rev)
    return out


def load_notes(notes_dir: Path) -> list[dict[str, Any]]:
    if not notes_dir.exists():
        return []
    notes: list[dict[str, Any]] = []
    for md in sorted(notes_dir.glob("*.md")):
        meta, body = parse_frontmatter(md.read_text(encoding="utf-8"))
        nid = str(meta.get("id") or md.stem).strip()
        title = str(meta.get("title") or md.stem).strip()
        updated_raw = meta.get("updatedAt", 0)
        try:
            updated_at = int(str(updated_raw).strip())
        except ValueError:
            updated_at = 0
        note: dict[str, Any] = {
            "id": nid,
            "title": title,
            "content": body.strip("\r\n"),
            "updatedAt": updated_at,
        }
        tags = meta.get("tags")
        if isinstance(tags, list) and tags:
            note["tags"] = tags
        notes.append(note)
    notes.sort(key=lambda n: n.get("updatedAt", 0), reverse=True)
    return notes


def read_json(path: Path) -> Any:
    if not path.exists():
        return None
    return json.loads(path.read_text(encoding="utf-8"))


def write_json_server_style(path: Path, data: Any) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    payload = json.dumps(data, ensure_ascii=False, indent=2, sort_keys=True)
    path.write_text(payload, encoding="utf-8", newline="\n")


def write_json_compact(path: Path, data: Any) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    payload = json.dumps(data, ensure_ascii=False, separators=(",", ":"))
    path.write_text(payload, encoding="utf-8", newline="\n")


def backup_file(src: Path, backup_root: Path, base: Path) -> None:
    if not src.exists():
        return
    rel = src.relative_to(base)
    dst = backup_root / rel
    dst.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(src, dst)


def dedupe_preserve(items: list[str]) -> list[str]:
    seen: set[str] = set()
    out: list[str] = []
    for item in items:
        if item and item not in seen:
            seen.add(item)
            out.append(item)
    return out


def main() -> int:
    parser = argparse.ArgumentParser(description="Import comfyui-Obsidian KB into comfyui-xyz-demo-rs.")
    parser.add_argument("--vault", type=Path, default=DEFAULT_VAULT, help="Path to comfyui-Obsidian vault")
    parser.add_argument("--dry-run", action="store_true", help="Preview changes without modifying files")
    parser.add_argument(
        "--include-emoji",
        action="store_true",
        help="Include raw Emoji表情 entries (excluded by default because egui has no color emoji font)",
    )
    args = parser.parse_args()

    vault = args.vault.resolve()
    root = repo_root()
    if not vault.exists():
        print(f"ERROR: vault not found: {vault}", file=sys.stderr)
        return 1

    kb_dir = vault / "01-词库汇总"
    mirror_dir = vault / "01-词库"
    wc_dir = vault / "02-通配符"
    tpl_dir = vault / "03-模板"
    notes_dir = vault / "05-记事本"

    dict_path = root / "assets" / "dist" / "data" / "prompt-library" / "all_prompts_merged.cleaned.json"
    manifest_path = root / "assets" / "dist" / "data" / "prompt-library" / "manifest.cleaned.json"
    prompts_path = root / "data" / "prompts_state.json"
    notes_path = root / "data" / "notes.json"
    wc_state_path = root / "data" / "wildcards_state.json"
    ui_state_path = root / "data" / "ui-state.json"

    # 1. Load unified KB (55k+ entries)
    old_dict = read_json(dict_path) or []
    old_dict_by_id = {e["id"]: e.get("text_en", "") for e in old_dict if isinstance(e, dict) and "id" in e}

    kb_entries, kb_favs = load_unified_kb(kb_dir, include_emoji=args.include_emoji)
    kb_ids = {e["id"] for e in kb_entries}
    kb_by_norm_en: dict[str, str] = {}
    for e in kb_entries:
        nk = norm_key(e["text_en"])
        if nk and nk not in kb_by_norm_en:
            kb_by_norm_en[nk] = e["id"]

    # 2. Load existing prompts_state + Obsidian mirror
    old_ps = read_json(prompts_path) or {}
    old_custom: list[dict[str, Any]] = list(old_ps.get("customEntries") or [])
    old_custom_by_id = {e["id"]: e.get("text_en", "") for e in old_custom if isinstance(e, dict) and "id" in e}
    old_id_to_en: dict[str, str] = {**old_dict_by_id, **old_custom_by_id}

    mirror_entries = load_mirror_entries(mirror_dir)
    meta_path = mirror_dir / "收藏与最近.md"
    mirror_meta = parse_frontmatter(meta_path.read_text(encoding="utf-8"))[0] if meta_path.exists() else {}

    # Keep only valid customEntries NOT already covered by the unified KB
    kept_custom: list[dict[str, Any]] = []
    kept_custom_ids: set[str] = set()
    kept_custom_en: set[str] = set()
    for src_entry in old_custom + mirror_entries:
        eid = str(src_entry.get("id") or "").strip()
        raw_en = str(src_entry.get("text_en") or "")
        # Drop broken legacy rows (empty text_en or truncated leading-underscore artifact like "_sheet_grab")
        if not eid or eid in kb_ids or eid in kept_custom_ids:
            continue
        if not raw_en.strip() or raw_en.strip().startswith("_"):
            continue
        nk = norm_key(raw_en)
        if nk and (nk in kb_by_norm_en or nk in kept_custom_en):
            continue
        kept_custom_ids.add(eid)
        if nk:
            kept_custom_en.add(nk)
        kept_custom.append(
            {
                "category": str(src_entry.get("category") or "手动新增"),
                "id": eid,
                "scope": infer_scope(str(src_entry.get("category") or ""), str(src_entry.get("scope") or "default")),
                "source": str(src_entry.get("source") or "我的词库"),
                "subcategory": str(src_entry.get("subcategory") or ""),
                "text_en": raw_en,
                "text_zh": str(src_entry.get("text_zh") or ""),
            }
        )

    valid_ids = kb_ids | kept_custom_ids

    def remap_id(rid: str) -> str | None:
        if rid in valid_ids:
            return rid
        old_en = old_id_to_en.get(rid)
        if old_en:
            nk = norm_key(old_en)
            if nk in kb_by_norm_en:
                return kb_by_norm_en[nk]
        return None

    raw_favs = list(old_ps.get("favorites") or []) + list(mirror_meta.get("favorites") or []) + kb_favs
    new_favs = dedupe_preserve([r for x in raw_favs if (r := remap_id(str(x))) is not None])

    raw_recs = list(old_ps.get("recents") or [])
    new_recs = dedupe_preserve([r for x in raw_recs if (r := remap_id(str(x))) is not None])[:RECENTS_LIMIT]

    # 3. Merge templates: Obsidian 03-模板 + any project-only templates
    vault_templates = load_templates(tpl_dir)
    vault_tpl_ids = {t["id"] for t in vault_templates}
    old_templates = list(old_ps.get("templates") or [])
    project_only_tpls = [t for t in old_templates if isinstance(t, dict) and t.get("id") not in vault_tpl_ids]
    merged_templates = vault_templates + project_only_tpls

    new_ps = {
        "customEntries": kept_custom,
        "favorites": new_favs,
        "recents": new_recs,
        "revision": int(old_ps.get("revision") or 0) + 1,
        "templates": merged_templates,
    }
    ps_compact_bytes = len(json.dumps(new_ps, ensure_ascii=False, separators=(",", ":")).encode("utf-8"))
    if ps_compact_bytes > BODY_LIMIT_BYTES:
        print(f"ERROR: prompts_state.json compact size {ps_compact_bytes} exceeds 2 MiB limit!", file=sys.stderr)
        return 1

    # 4. Wildcards
    vault_wcs = load_wildcards(wc_dir)
    old_wc_state = read_json(wc_state_path) or {"revision": 0, "files": {}}
    wc_changes: list[str] = []
    for name, (content, _) in vault_wcs.items():
        wc_file = root / "data" / "wildcards" / f"{name}.txt"
        old_content = wc_file.read_text(encoding="utf-8") if wc_file.exists() else ""
        if old_content.replace("\r\n", "\n") != content.replace("\r\n", "\n"):
            wc_changes.append(name)

    # 5. Notes (merge: vault takes precedence on same id, project-only notes preserved)
    old_notes_obj = read_json(notes_path) or {"revision": 0, "notes": []}
    old_notes = list(old_notes_obj.get("notes") or [])
    vault_notes = load_notes(notes_dir)
    vault_note_ids = {n["id"] for n in vault_notes}
    project_only_notes = [n for n in old_notes if isinstance(n, dict) and n.get("id") not in vault_note_ids]
    merged_notes = vault_notes + project_only_notes
    notes_changed = merged_notes != old_notes

    # 6. Wheel sectors in ui-state.json
    old_ui = read_json(ui_state_path)
    ui_changed = False
    new_ui = old_ui
    if isinstance(old_ui, dict) and isinstance(old_ui.get("data"), dict):
        wheel = old_ui["data"].get("comfyui_xyz_wheel")
        if isinstance(wheel, dict) and isinstance(wheel.get("sectors"), list):
            for sector in wheel["sectors"]:
                if not isinstance(sector, dict):
                    continue
                extra = WHEEL_SECTOR_KB_CATS.get(str(sector.get("id") or ""))
                if not extra:
                    continue
                cats = list(sector.get("categories") or [])
                for cat in extra:
                    if cat not in cats:
                        cats.append(cat)
                        ui_changed = True
                sector["categories"] = cats
            if ui_changed:
                new_ui = dict(old_ui)
                new_ui["revision"] = int(old_ui.get("revision") or 0) + 1

    # 7. Manifest
    scope_counts = Counter(e["scope"] for e in kb_entries)
    cat_counts = Counter(e["category"] for e in kb_entries)
    src_counts = Counter(e["source"] for e in kb_entries)
    manifest = {
        "created_at": dt.datetime.now(dt.timezone.utc).isoformat(),
        "source_vault": str(vault),
        "source_dir": str(kb_dir),
        "encoding": "utf-8",
        "record_count_after": len(kb_entries),
        "sources": dict(src_counts.most_common()),
        "scopes": dict(scope_counts),
        "top_categories": dict(cat_counts.most_common()),
        "notes": [
            "Generated by scripts/import-obsidian-kb.py from comfyui-Obsidian 01-词库汇总.",
            "Category '负向提示词' mapped to scope='negative_default'; 'R18' mapped to scope='r18'.",
            "Legacy search_text/preview/extra_id omitted to minimize embedded exe and memory footprint.",
        ],
    }

    dict_compact_bytes = len(json.dumps(kb_entries, ensure_ascii=False, separators=(",", ":")).encode("utf-8"))

    print(f"Vault            : {vault}")
    print(f"Unified KB       : {len(old_dict)} -> {len(kb_entries)} entries ({dict_compact_bytes / 1024 / 1024:.2f} MiB compact JSON)")
    print(f"KB scopes        : {dict(scope_counts)}")
    print(f"KB categories    : {len(cat_counts)}")
    print(f"customEntries    : {len(old_custom)} -> {len(kept_custom)} (deduped against unified KB)")
    print(f"favorites        : {len(old_ps.get('favorites') or [])} -> {len(new_favs)}")
    print(f"recents          : {len(old_ps.get('recents') or [])} -> {len(new_recs)}")
    print(f"templates        : {len(old_templates)} -> {len(merged_templates)} (vault {len(vault_templates)} + project-only {len(project_only_tpls)})")
    print(f"prompts_state    : {ps_compact_bytes:,} / {BODY_LIMIT_BYTES:,} B compact JSON")
    print(f"wildcards changed: {wc_changes if wc_changes else 'none'}")
    print(f"notes changed    : {notes_changed} (vault {len(vault_notes)} + project-only {len(project_only_notes)})")
    print(f"ui wheel updated : {ui_changed}")

    if args.dry_run:
        print("[dry-run] No files modified.")
        return 0

    ts = dt.datetime.now().strftime("%Y%m%d-%H%M%S")
    backup_root = root / ".scratch" / f"kb-backup-{ts}"
    for p in (dict_path, manifest_path, prompts_path, notes_path, wc_state_path, ui_state_path):
        backup_file(p, backup_root, root)
    for name in wc_changes:
        backup_file(root / "data" / "wildcards" / f"{name}.txt", backup_root, root)

    write_json_compact(dict_path, kb_entries)
    write_json_compact(manifest_path, manifest)
    write_json_server_style(prompts_path, new_ps)

    if wc_changes:
        wc_files = dict(old_wc_state.get("files") or {})
        wc_rev = int(old_wc_state.get("revision") or 0)
        for name in wc_changes:
            content, _ = vault_wcs[name]
            wc_file = root / "data" / "wildcards" / f"{name}.txt"
            wc_file.parent.mkdir(parents=True, exist_ok=True)
            wc_file.write_text(content, encoding="utf-8", newline="\n")
            wc_rev += 1
            wc_files[name] = wc_rev
        write_json_server_style(wc_state_path, {"files": wc_files, "revision": wc_rev})

    if notes_changed:
        new_notes_obj = {
            "notes": merged_notes,
            "revision": int(old_notes_obj.get("revision") or 0) + 1,
        }
        write_json_server_style(notes_path, new_notes_obj)

    if ui_changed:
        write_json_server_style(ui_state_path, new_ui)

    print(f"Backup saved to  : {backup_root}")
    print("Done.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
