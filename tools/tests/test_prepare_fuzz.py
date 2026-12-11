"""Preparation isolation/identity contracts, not coverage-engine verification."""
import hashlib
import json
from pathlib import Path
import sys
import tempfile
import tomllib
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import prepare_fuzz

REPOSITORY = Path(__file__).resolve().parents[2]


class FuzzPreparation(unittest.TestCase):
    def test_tooling_inventory_matches_both_independent_lock_snapshots(self):
        inventory = json.loads((REPOSITORY / "docs/fuzz-dependency-inventory.json").read_text(encoding="utf-8"))
        for environment, filename in (("cargo-fuzz", "cargo-fuzz.Cargo.lock.in"),
                                      ("targets", "targets.Cargo.lock.in")):
            lock = tomllib.loads((REPOSITORY / "tools/fuzz_templates" / filename).read_text(encoding="utf-8"))
            expected = {(p["name"], p["version"]): p["checksum"]
                        for p in lock["package"] if p.get("source")}
            actual = {(p["name"], p["version"]): p["checksum_sha256"]
                      for p in inventory["environments"][environment]}
            self.assertEqual(actual, expected)
            self.assertTrue(all(p["license"] for p in inventory["environments"][environment]))

    def test_source_and_onedrive_destinations_refused_before_creation(self):
        for parent in (REPOSITORY / "forbidden-fuzz-preparation",
                       Path(tempfile.gettempdir()) / "OneDrive" / "forbidden-fuzz-preparation"):
            existed = parent.exists()
            with self.assertRaises(ValueError):
                prepare_fuzz.prepare(REPOSITORY, parent)
            self.assertEqual(parent.exists(), existed)

    def test_manifest_is_independent_and_pinned_without_changing_product_lock(self):
        before = (REPOSITORY / "Cargo.lock").read_bytes()
        with tempfile.TemporaryDirectory(prefix="synthetic-fuzz-prepare-") as directory:
            root = prepare_fuzz.prepare(REPOSITORY, Path(directory) / "space café")
            value = tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8"))
            self.assertEqual(value["workspace"]["members"], ["."])
            self.assertFalse(value["package"]["publish"])
            self.assertEqual(value["dependencies"]["libfuzzer-sys"], "=0.4.13")
            self.assertEqual(Path(value["dependencies"]["diagnostic-core"]["path"]),
                             REPOSITORY / "crates/diagnostic-core")
            self.assertEqual((root / "Cargo.lock").read_bytes(),
                             (REPOSITORY / "tools/fuzz_templates/targets.Cargo.lock.in").read_bytes())
            self.assertFalse((root / "rust-toolchain.toml").exists())
        self.assertEqual((REPOSITORY / "Cargo.lock").read_bytes(), before)

    def test_fresh_preparation_preserves_existing_workspace(self):
        with tempfile.TemporaryDirectory(prefix="synthetic-fuzz-prepare-") as directory:
            first = prepare_fuzz.prepare(REPOSITORY, Path(directory))
            sentinel = first / "owner-sentinel"
            sentinel.write_text("synthetic", encoding="utf-8")
            second = prepare_fuzz.prepare(REPOSITORY, Path(directory))
            self.assertNotEqual(first, second)
            self.assertEqual(sentinel.read_text(encoding="utf-8"), "synthetic")

    def test_oracle_snapshot_and_corpora_have_explicit_identity(self):
        with tempfile.TemporaryDirectory(prefix="synthetic-fuzz-prepare-") as directory:
            root = prepare_fuzz.prepare(REPOSITORY, Path(directory))
            metadata = json.loads((root / "preparation.json").read_text(encoding="utf-8"))
            self.assertEqual(metadata["status"], "prepared_not_built_or_fuzzed")
            self.assertEqual(metadata["oracle_sha256"], hashlib.sha256((root / "fuzz_oracles.rs").read_bytes()).hexdigest())
            self.assertEqual(metadata["lock_sha256"], hashlib.sha256((root / "Cargo.lock").read_bytes()).hexdigest())
            for target in ("recording_parse", "recording_replay"):
                self.assertEqual(len(list((root / "corpus" / target).iterdir())), 6)
                self.assertEqual((root / "corpus" / target / "empty").read_bytes(), b"")
                self.assertEqual((root / "fuzz_targets" / f"{target}.rs").read_bytes(),
                                 (REPOSITORY / "tools/fuzz_templates" / f"{target}.rs.in").read_bytes())


if __name__ == "__main__":
    unittest.main()
