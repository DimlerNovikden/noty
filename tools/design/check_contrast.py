"""Verify NotY design token contrast pairs against WCAG 2.x thresholds.

Usage: python tools/design/check_contrast.py
Exit code 1 if any pair is below its minimum ratio.
"""
from __future__ import annotations

import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
TOKENS = ROOT / "docs" / "design" / "tokens.json"


def lum(hex_color: str) -> float:
    h = hex_color.lstrip("#")
    rgb = [int(h[i : i + 2], 16) / 255 for i in (0, 2, 4)]
    lin = [c / 12.92 if c <= 0.03928 else ((c + 0.055) / 1.055) ** 2.4 for c in rgb]
    return 0.2126 * lin[0] + 0.7152 * lin[1] + 0.0722 * lin[2]


def ratio(a: str, b: str) -> float:
    la, lb = lum(a), lum(b)
    hi, lo = max(la, lb), min(la, lb)
    return (hi + 0.05) / (lo + 0.05)


def main() -> int:
    data = json.loads(TOKENS.read_text(encoding="utf-8"))
    failed = 0
    for theme in ("light", "dark"):
        palette = data["color"][theme]
        print(f"== {theme} ==")
        for fg, bg, minimum in data["contrastPairs"]:
            r = ratio(palette[fg], palette[bg])
            ok = r >= minimum
            failed += 0 if ok else 1
            print(f"{'PASS' if ok else 'FAIL'} {fg} on {bg}: {r:.2f}:1 (min {minimum})")
    print("ALL PASS" if failed == 0 else f"{failed} FAILED")
    return 0 if failed == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
