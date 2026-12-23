"""Generate a compact CycloneDX 1.5 JSON SBOM from `cargo metadata`.

Usage: python tools/sbom.py [output.json]
Default output: docs/sbom.cdx.json
"""
from __future__ import annotations

import json
import subprocess
import sys
import uuid
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def main() -> int:
    out = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "docs" / "sbom.cdx.json"
    cargo = str(Path.home() / ".cargo" / "bin" / "cargo.exe")
    cmd = [cargo if Path(cargo).exists() else "cargo", "metadata", "--format-version", "1", "--locked"]
    meta = json.loads(subprocess.check_output(cmd, cwd=ROOT, text=True, encoding="utf-8"))
    components = []
    seen = set()
    for pkg in meta["packages"]:
        key = (pkg["name"], pkg["version"])
        if key in seen:
            continue
        seen.add(key)
        comp = {
            "type": "library",
            "name": pkg["name"],
            "version": pkg["version"],
            "purl": f"pkg:cargo/{pkg['name']}@{pkg['version']}",
        }
        if pkg.get("license"):
            comp["licenses"] = [{"license": {"name": pkg["license"]}}]
        components.append(comp)
    components.sort(key=lambda c: (c["name"], c["version"]))
    sbom = {
        "bomFormat": "CycloneDX",
        "specVersion": "1.5",
        "serialNumber": f"urn:uuid:{uuid.uuid5(uuid.NAMESPACE_URL, 'https://noty.local/sbom/0.1.0')}",
        "version": 1,
        "metadata": {
            "component": {
                "type": "application",
                "name": "noty",
                "version": "0.1.0",
                "licenses": [{"license": {"id": "MIT"}}],
            },
            "tools": [{"name": "tools/sbom.py", "version": "0.1.0"}],
        },
        "components": components,
    }
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(sbom, ensure_ascii=False, indent=2), encoding="utf-8")
    print(f"SBOM written: {out} ({len(components)} components)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
