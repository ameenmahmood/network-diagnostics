"""Prepare external candidate files only: no downloads, installs or commands."""
import hashlib
import json
import os
from pathlib import Path
import sys
import tempfile
import tomllib


def prepare(repository: Path, parent: Path) -> Path:
    repository = repository.resolve(strict=True)
    parent = parent.resolve()
    if parent.is_relative_to(repository) or any("onedrive" in p.lower() for p in parent.parts):
        raise ValueError("fuzz preparation must be outside source/OneDrive")
    templates = repository / "tools/fuzz_templates"
    manifest = (templates / "Cargo.toml.in").read_text(encoding="utf-8")
    for token, path in (("MODEL", repository / "crates/diagnostic-model"),
                        ("CORE", repository / "crates/diagnostic-core")):
        needle = f'"@{token}_PATH@"'
        if manifest.count(needle) != 1:
            raise ValueError("candidate template placeholder is invalid")
        manifest = manifest.replace(needle, json.dumps(path.as_posix(), ensure_ascii=False))
    parsed = tomllib.loads(manifest)
    if parsed["dependencies"]["libfuzzer-sys"] != "=0.4.13" or parsed["package"]["publish"]:
        raise ValueError("candidate dependency/publication contract changed")
    lock = (templates / "targets.Cargo.lock.in").read_bytes()
    packages = tomllib.loads(lock.decode("utf-8"))["package"]
    if sum(p["name"] == "libfuzzer-sys" and p["version"] == "0.4.13" for p in packages) != 1:
        raise ValueError("reviewed target lockfile changed")
    oracle = (repository / "tools/fuzz_oracles.rs").read_bytes()
    seeds = {name: (templates / "seeds" / f"{name}.json").read_bytes()
             for name in ("redacted", "sensitive", "gap", "invalid")}
    if any(len(data) > 65536 for data in seeds.values()):
        raise ValueError("prepared seed exceeds its bound")
    seeds.update({"empty": b"", "truncated": b"{"})
    parent.mkdir(parents=True, exist_ok=True)
    # Fresh exclusive allocation: never adopt, overwrite or recursively clean a
    # caller-selected workspace. All subsequent files live in this owned root.
    root = Path(tempfile.mkdtemp(prefix="recording-v1-", dir=parent))
    (root / "Cargo.toml").write_text(manifest, encoding="utf-8", newline="\n")
    (root / "Cargo.lock").write_bytes(lock)
    (root / "fuzz_oracles.rs").write_bytes(oracle)
    targets = root / "fuzz_targets"
    targets.mkdir()
    for target in ("recording_parse", "recording_replay"):
        (targets / f"{target}.rs").write_bytes((templates / f"{target}.rs.in").read_bytes())
        corpus = root / "corpus" / target
        corpus.mkdir(parents=True)
        (root / "artifacts" / target).mkdir(parents=True)
        for name, data in seeds.items():
            (corpus / name).write_bytes(data)
    metadata = {"preparation_version": 1, "status": "prepared_not_built_or_fuzzed",
                "oracle_sha256": hashlib.sha256(oracle).hexdigest(),
                "lock_sha256": hashlib.sha256(lock).hexdigest(),
                "candidate_cargo_fuzz": "0.13.2", "candidate_libfuzzer_sys": "0.4.13",
                "candidate_nightly": "nightly-2026-12-08", "seed_count_per_target": len(seeds),
                "max_input_bytes": 1048576}
    (root / "preparation.json").write_text(json.dumps(metadata, indent=2)+"\n", encoding="utf-8")
    (root / "NOT_BUILT.txt").write_text(
        "Candidate preparation only. No Cargo command, tool installation, dependency resolution, "
        "sanitizer check or coverage-guided run has occurred. See repository docs/FUZZING.md "
        "and obtain the required setup/run approval first. Do not publish generated Cargo.toml "
        "(it contains local source paths), corpora, artifacts or logs.\n", encoding="utf-8")
    return root


def main() -> int:
    repository = Path(__file__).resolve().parent.parent
    parent = Path(os.environ["LOCALAPPDATA"]) / "NetworkDiagnosticDev/fuzz/prepared"
    root = prepare(repository, parent)
    print(f"Prepared candidate only: {root}")
    print("No tools installed, dependencies fetched, commands executed or fuzzing started.")
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, ValueError, KeyError):
        print("Fuzz candidate preparation failed; no commands or installations attempted.", file=sys.stderr)
        sys.exit(1)
