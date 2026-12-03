"""Generate path-free Cargo license inventory and CycloneDX 1.6 source SBOM.

Pipe `cargo metadata --locked --format-version 1` to this script. Use --check
in CI. No local manifest paths, runtime diagnostics, or user identity are saved.
The SBOM describes Cargo resolution, including target-specific/optional entries;
it is not a claim that every resolved package is linked into the Windows binary.
"""
import json
from pathlib import Path
import sys
import tomllib
from urllib.parse import quote


def serialize(value):
    return json.dumps(value, indent=2, ensure_ascii=True) + "\n"


def main():
    root = Path(__file__).resolve().parent.parent
    metadata = json.load(sys.stdin)
    lock = tomllib.loads((root / "Cargo.lock").read_text(encoding="utf-8"))
    checksums = {(p["name"], p["version"]): p.get("checksum") for p in lock["package"]}
    packages = sorted(metadata["packages"], key=lambda p: (p["name"], p["version"]))
    refs = {p["id"]: f"pkg:cargo/{quote(p['name'], safe='.-_')}@{quote(p['version'], safe='.-_')}" for p in packages}
    inventory = []
    components = []
    for package in packages:
        license_text = package.get("license")
        if package.get("source"):
            if not license_text:
                raise ValueError(f"Missing dependency license: {package['name']}")
            inventory.append({key: package.get(key) for key in ("name", "version", "license", "repository")})
        component = {"type": "library", "bom-ref": refs[package["id"]], "name": package["name"], "version": package["version"], "purl": refs[package["id"]]}
        if license_text:
            component["licenses"] = [{"expression": license_text.replace("MIT/Apache-2.0", "MIT OR Apache-2.0")}]
        checksum = checksums.get((package["name"], package["version"]))
        if checksum:
            component["hashes"] = [{"alg": "SHA-256", "content": checksum}]
        components.append(component)
    dependencies = sorted(
        ({"ref": refs[n["id"]], "dependsOn": sorted(refs[d] for d in n["dependencies"])} for n in metadata["resolve"]["nodes"]),
        key=lambda n: n["ref"],
    )
    sbom = {"bomFormat": "CycloneDX", "specVersion": "1.6", "version": 1, "components": components, "dependencies": dependencies}
    for relative, value in (("docs/dependency-inventory.json", inventory), ("docs/sbom.cdx.json", sbom)):
        expected = serialize(value)
        path = root / relative
        if "--check" in sys.argv:
            if not path.exists() or path.read_text(encoding="utf-8") != expected:
                raise ValueError(f"Stale dependency inventory: {relative}")
        else:
            path.write_text(expected, encoding="utf-8", newline="\n")
    print(f"Verified {len(inventory)} third-party package entries and {len(components)} source components.")


if __name__ == "__main__":
    main()
