#!/usr/bin/env python3
"""Unit tests for tools/localization/localize.py.

Run with:
  python3 -m unittest discover -s tools/localization -v
"""

from __future__ import annotations

import json
import tempfile
import unittest
from pathlib import Path

import localize


def make_fixture(root: Path) -> tuple[Path, Path]:
    vendored = root / "crates" / "tc-ui" / "assets" / "i18n"
    rebuild = root / "crates" / "tc-ui" / "assets" / "i18n-rebuild"
    vendored.mkdir(parents=True)
    rebuild.mkdir(parents=True)

    vendored_en = {"common.close": "Close"}
    rebuild_en = {
        "a.first": "Saved {n} changes.",
        "b.second": "Visit https://example.org/help for details.",
        "book.ruth": "Ruth",
    }
    localize.write_json(vendored / "en.json", vendored_en)
    localize.write_json(rebuild / "en.json", rebuild_en)

    for lang in localize.TARGET_LOCALES:
        localize.write_json(vendored / f"{lang}.json", {"common.close": f"Close-{lang}"})
        localize.write_json(rebuild / f"{lang}.json", {"a.first": f"OK {lang} {{n}}."})
        localize.write_json(rebuild / f"{lang}.pending.json", ["b.second", "book.ruth"])

    return vendored, rebuild


class LocalizeTests(unittest.TestCase):
    def test_validate_passes_on_valid_fixture_and_strict_fails_on_pending(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            make_fixture(root)
            self.assertEqual(localize.main(["--repo", str(root), "validate"]), 0)
            self.assertEqual(localize.main(["--repo", str(root), "validate", "--strict"]), 1)

    def test_apply_merges_in_en_order_and_clears_pending(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            _, rebuild = make_fixture(root)
            incoming = root / "fr_in.json"
            localize.write_json(
                incoming,
                {
                    "book.ruth": "Ruth",
                    "b.second": "Consultez https://example.org/help pour plus de détails.",
                },
            )
            self.assertEqual(
                localize.main(["--repo", str(root), "apply", "fr", str(incoming)]), 0
            )
            fr = localize.load_object(rebuild / "fr.json")
            self.assertEqual(list(fr.keys()), ["a.first", "b.second", "book.ruth"])
            self.assertEqual(localize.load_list(rebuild / "fr.pending.json"), [])
            self.assertEqual(
                localize.main(["--repo", str(root), "validate", "--strict", "fr"]), 0
            )

    def test_apply_refuses_placeholder_mismatch_without_writing(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            _, rebuild = make_fixture(root)
            before = (rebuild / "fr.json").read_text(encoding="utf-8")
            bad = root / "bad.json"
            localize.write_json(bad, {"a.first": "Enregistré sans variable."})
            self.assertEqual(localize.main(["--repo", str(root), "apply", "fr", str(bad)]), 1)
            self.assertEqual((rebuild / "fr.json").read_text(encoding="utf-8"), before)

    def test_apply_refuses_copied_english_sentence(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            make_fixture(root)
            bad = root / "bad.json"
            localize.write_json(bad, {"b.second": "Visit https://example.org/help for details."})
            self.assertEqual(localize.main(["--repo", str(root), "apply", "fr", str(bad)]), 1)

    def test_apply_refuses_url_mismatch(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            make_fixture(root)
            bad = root / "bad.json"
            localize.write_json(bad, {"b.second": "Consultez https://wrong.example pour aider."})
            self.assertEqual(localize.main(["--repo", str(root), "apply", "fr", str(bad)]), 1)

    def test_apply_refuses_unknown_or_shadowed_key(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            make_fixture(root)
            bad = root / "bad.json"
            localize.write_json(bad, {"common.close": "Fermer"})
            self.assertEqual(localize.main(["--repo", str(root), "apply", "fr", str(bad)]), 1)

    def test_validate_catches_duplicate_json_keys(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            _, rebuild = make_fixture(root)
            (rebuild / "fr.json").write_text(
                '{"a.first": "A {n}", "a.first": "B {n}"}\n', encoding="utf-8"
            )
            self.assertEqual(localize.main(["--repo", str(root), "validate", "fr"]), 1)

    def test_extract_with_context(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            make_fixture(root)
            out = root / "pending.json"
            self.assertEqual(
                localize.main(
                    [
                        "--repo",
                        str(root),
                        "extract",
                        "--lang",
                        "fr",
                        "--with-context",
                        "--out",
                        str(out),
                    ]
                ),
                0,
            )
            data = json.loads(out.read_text(encoding="utf-8"))
            self.assertEqual(data["pending_count"], 2)
            self.assertIn("b.second", data["entries"])


if __name__ == "__main__":
    unittest.main()
