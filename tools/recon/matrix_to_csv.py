"""Convert docs/recon/feature-matrix.md tables into docs/recon/features.csv.

Usage: python tools/recon/matrix_to_csv.py
"""
from __future__ import annotations

import csv
import re
import sys
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SRC = ROOT / "docs" / "recon" / "feature-matrix.md"
DST = ROOT / "docs" / "recon" / "features.csv"


def main() -> int:
    text = SRC.read_text(encoding="utf-8")
    area = ""
    rows = []
    for line in text.splitlines():
        if line.startswith("## "):
            area = re.sub(r"^##\s+\d+\.\s*", "", line).strip()
        if not re.match(r"^\|\s*F\d+\s*\|", line):
            continue
        cells = [c.strip() for c in line.strip().strip("|").split("|")]
        if len(cells) < 6:
            continue
        fid, feature, source, priority, impl, risks = cells[:6]
        clone = "yes" if priority in ("Must", "Should") else "no"
        notes = "" if clone == "yes" else f"deferred ({priority}): {impl}"
        if risks:
            notes = (notes + " " if notes else "") + f"risk: {risks}"
        rows.append(
            {
                "id": fid,
                "feature": feature,
                "area": area,
                "priority": priority,
                "original": "no" if source == "требование" else "yes",
                "clone": clone,
                "notes": notes,
            }
        )
    with DST.open("w", encoding="utf-8", newline="") as f:
        w = csv.DictWriter(f, fieldnames=["id", "feature", "area", "priority", "original", "clone", "notes"])
        w.writeheader()
        w.writerows(rows)
    counts = Counter(r["priority"] for r in rows)
    print(f"wrote {len(rows)} features -> {DST}")
    print("priority:", dict(counts))
    ids = [r["id"] for r in rows]
    dup = [i for i, c in Counter(ids).items() if c > 1]
    if dup:
        print("DUPLICATE IDS:", dup)
        return 1
    missing = sorted(set(range(1, 67)) - {int(i[1:]) for i in ids})
    if missing:
        print("MISSING IDS:", missing)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
