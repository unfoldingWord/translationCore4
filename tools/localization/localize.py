#!/usr/bin/env python3
"""Localization toolkit for translationCore4 (crates/tc-ui/assets/i18n-rebuild/).

Subcommands:
  status    Show translated and pending counts for every target language.
  extract   Dump pending keys with English source strings (and optional sibling context).
  apply     Validate and merge a JSON object of translations into <lang>.json and <lang>.pending.json.
  validate  Check structure, placeholders, URLs, HTML tags, shadowing, and English copies.

Uses only the Python 3 standard library. Run with --help for options.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from collections import Counter
from pathlib import Path

TARGET_LOCALES: tuple[str, ...] = (
    "es-419",
    "fr",
    "hi",
    "pt-BR",
    "id",
    "uk",
    "ru",
    "vi",
    "ar",
)

PLACEHOLDER_RE = re.compile(r"\{[A-Za-z_][A-Za-z0-9_]*\}")
URL_RE = re.compile(r"https?://[^\s<>\"']+")
TAG_RE = re.compile(r"</?[A-Za-z][^>]*>")
WORD_RE = re.compile(r"[A-Za-z0-9]+")

# Multi-word English strings permitted verbatim in target catalogs (product/format names).
ALLOWED_ENGLISH: frozenset[str] = frozenset(
    {
        "translationCore",
        "translationCore4",
        "translationCore 4",
        "Scripture Burrito",
        "Scripture Burrito (.zip)",
        "Open Bible Stories",
        "unfoldingWord Literal Text",
        "unfoldingWord Simplified Text",
        "BT Servant",
    }
)


def default_repo_root() -> Path:
    return Path(__file__).resolve().parents[2]


def catalog_dirs(repo_root: Path) -> tuple[Path, Path]:
    assets = repo_root / "crates" / "tc-ui" / "assets"
    return assets / "i18n", assets / "i18n-rebuild"


def _reject_duplicates(pairs: list[tuple[str, object]]) -> dict[str, object]:
    out: dict[str, object] = {}
    for key, value in pairs:
        if key in out:
            raise ValueError(f"duplicate key: {key}")
        out[key] = value
    return out


def _reject_constant(value: str) -> object:
    raise ValueError(f"invalid JSON constant: {value}")


def load_object(path: Path) -> dict[str, str]:
    raw = json.loads(
        path.read_text(encoding="utf-8"),
        object_pairs_hook=_reject_duplicates,
        parse_constant=_reject_constant,
    )
    if not isinstance(raw, dict):
        raise ValueError(f"{path}: expected a JSON object")
    result: dict[str, str] = {}
    for key, value in raw.items():
        if not isinstance(value, str) or not value.strip():
            raise ValueError(f"{path}: {key}: expected a non-empty string")
        result[key] = value
    return result


def load_list(path: Path) -> list[str]:
    raw = json.loads(path.read_text(encoding="utf-8"), parse_constant=_reject_constant)
    if not isinstance(raw, list) or not all(isinstance(item, str) for item in raw):
        raise ValueError(f"{path}: expected a JSON array of strings")
    if len(raw) != len(set(raw)):
        dupes = [k for k, n in Counter(raw).items() if n > 1]
        raise ValueError(f"{path}: duplicate pending keys: {dupes}")
    return raw


def write_json(path: Path, data: object) -> None:
    path.write_text(json.dumps(data, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")


def placeholders(text: str) -> Counter[str]:
    return Counter(PLACEHOLDER_RE.findall(text))


def urls(text: str) -> Counter[str]:
    return Counter(URL_RE.findall(text))


def tags(text: str) -> Counter[str]:
    return Counter(TAG_RE.findall(text))


def may_equal_english(key: str, source: str) -> bool:
    if key.startswith("book."):
        return True
    if source.strip() in ALLOWED_ENGLISH:
        return True
    stripped = PLACEHOLDER_RE.sub(" ", source)
    return len(WORD_RE.findall(stripped)) <= 1


def validate_entry(lang: str, key: str, source: str, translated: str) -> list[str]:
    errs: list[str] = []
    if not isinstance(translated, str) or not translated.strip():
        return [f"{lang}: {key}: empty or non-string value"]
    if placeholders(translated) != placeholders(source):
        errs.append(
            f"{lang}: {key}: placeholder mismatch "
            f"(expected {dict(placeholders(source))}, got {dict(placeholders(translated))})"
        )
    if urls(translated) != urls(source):
        errs.append(
            f"{lang}: {key}: URL mismatch "
            f"(expected {dict(urls(source))}, got {dict(urls(translated))})"
        )
    if tags(translated) != tags(source):
        errs.append(
            f"{lang}: {key}: HTML tag mismatch "
            f"(expected {dict(tags(source))}, got {dict(tags(translated))})"
        )
    if translated == source and not may_equal_english(key, source):
        errs.append(f"{lang}: {key}: copied English sentence verbatim")
    return errs


def validate_locale(
    vendored_en: dict[str, str],
    rebuild_en: dict[str, str],
    rebuild_dir: Path,
    lang: str,
    *,
    strict: bool = False,
) -> tuple[int, int, list[str]]:
    errs: list[str] = []
    cat_path = rebuild_dir / f"{lang}.json"
    pending_path = rebuild_dir / f"{lang}.pending.json"

    try:
        translated = load_object(cat_path)
    except Exception as exc:  # noqa: BLE001
        return 0, 0, [f"{lang}: failed to load {cat_path.name}: {exc}"]

    try:
        pending = load_list(pending_path)
    except Exception as exc:  # noqa: BLE001
        return len(translated), 0, [f"{lang}: failed to load {pending_path.name}: {exc}"]

    pending_set = set(pending)
    en_set = set(rebuild_en)
    tr_set = set(translated)

    overlap = sorted(tr_set & pending_set)
    if overlap:
        errs.append(f"{lang}: keys both translated and pending: {overlap}")

    unknown_tr = sorted(tr_set - en_set)
    if unknown_tr:
        errs.append(f"{lang}: translated keys absent from en.json: {unknown_tr}")

    unknown_pend = sorted(pending_set - en_set)
    if unknown_pend:
        errs.append(f"{lang}: pending keys absent from en.json: {unknown_pend}")

    missing = sorted(en_set - tr_set - pending_set)
    if missing:
        errs.append(f"{lang}: keys neither translated nor pending: {missing}")

    shadowed = sorted(tr_set & set(vendored_en))
    if shadowed:
        errs.append(f"{lang}: rebuild keys shadow vendored i18n/ keys: {shadowed}")

    for key, text in translated.items():
        if key in rebuild_en:
            errs.extend(validate_entry(lang, key, rebuild_en[key], text))

    if strict and pending:
        errs.append(f"{lang}: {len(pending)} pending key(s) remain (--strict)")

    return len(translated), len(pending), errs


def cmd_status(args: argparse.Namespace) -> int:
    vendored_dir, rebuild_dir = catalog_dirs(Path(args.repo))
    rebuild_en = load_object(rebuild_dir / "en.json")
    vendored_en = load_object(vendored_dir / "en.json")
    print(f"en.json: {len(rebuild_en)} rebuild keys ({len(vendored_en)} vendored keys)")
    any_pending = False
    for lang in TARGET_LOCALES:
        tr = load_object(rebuild_dir / f"{lang}.json")
        pend = load_list(rebuild_dir / f"{lang}.pending.json")
        if pend:
            any_pending = True
        print(f"  {lang:6s}: {len(tr):4d} translated, {len(pend):4d} pending")
    return 1 if (args.strict and any_pending) else 0


def cmd_extract(args: argparse.Namespace) -> int:
    vendored_dir, rebuild_dir = catalog_dirs(Path(args.repo))
    rebuild_en = load_object(rebuild_dir / "en.json")
    lang = args.lang
    pending = load_list(rebuild_dir / f"{lang}.pending.json")

    if not args.with_context:
        payload: object = {k: rebuild_en[k] for k in pending if k in rebuild_en}
    else:
        vendored_lang = load_object(vendored_dir / f"{lang}.json")
        rebuild_lang = load_object(rebuild_dir / f"{lang}.json")
        combined = {**vendored_lang, **rebuild_lang}
        entries: dict[str, object] = {}
        for k in pending:
            if k not in rebuild_en:
                continue
            prefix = k.split(".", 1)[0] + "."
            siblings = {
                sk: combined[sk]
                for sk in sorted(combined)
                if sk.startswith(prefix) and sk != k
            }
            entries[k] = {
                "en": rebuild_en[k],
                "placeholders": sorted(PLACEHOLDER_RE.findall(rebuild_en[k])),
                "siblings": dict(list(siblings.items())[:5]),
            }
        payload = {"lang": lang, "pending_count": len(entries), "entries": entries}

    text = json.dumps(payload, indent=2, ensure_ascii=False) + "\n"
    if args.out:
        Path(args.out).write_text(text, encoding="utf-8")
        print(f"Wrote {len(pending)} pending key(s) for {lang} to {args.out}")
    else:
        sys.stdout.write(text)
    return 0


def cmd_apply(args: argparse.Namespace) -> int:
    lang = args.lang
    if lang not in TARGET_LOCALES:
        print(f"ERROR: unknown locale {lang!r}; expected one of {TARGET_LOCALES}", file=sys.stderr)
        return 2

    vendored_dir, rebuild_dir = catalog_dirs(Path(args.repo))
    vendored_en = load_object(vendored_dir / "en.json")
    rebuild_en = load_object(rebuild_dir / "en.json")
    incoming = load_object(Path(args.input))

    errs: list[str] = []
    for key, text in incoming.items():
        if key not in rebuild_en:
            errs.append(f"{lang}: {key}: not in i18n-rebuild/en.json")
            continue
        if key in vendored_en:
            errs.append(f"{lang}: {key}: shadows vendored i18n/en.json")
            continue
        errs.extend(validate_entry(lang, key, rebuild_en[key], text))

    if errs:
        print(f"REFUSED {lang}: {len(errs)} validation error(s):", file=sys.stderr)
        for err in errs:
            print(f"  - {err}", file=sys.stderr)
        return 1

    cat_path = rebuild_dir / f"{lang}.json"
    pending_path = rebuild_dir / f"{lang}.pending.json"
    existing = load_object(cat_path)
    pending = load_list(pending_path)

    # Preserve existing key order, then append newly translated keys in en.json order.
    merged: dict[str, str] = {}
    for key, value in existing.items():
        merged[key] = incoming.get(key, value)
    for key in rebuild_en:
        if key not in merged and key in incoming:
            merged[key] = incoming[key]

    remaining_pending = [k for k in pending if k not in incoming]

    write_json(cat_path, merged)
    write_json(pending_path, remaining_pending)

    prepare_touched = [k for k in incoming if k.startswith("prepare.")]
    print(
        f"APPLIED {lang}: {len(incoming)} key(s) merged "
        f"({len(merged)} translated, {len(remaining_pending)} pending)"
    )
    if prepare_touched:
        print(
            "NOTE: prepare.* keys changed; regenerate app/prepare.html with:\n"
            "  UPDATE_PREPARE=1 cargo test -p tc-ui --test prepare_page\n"
            "  cargo test -p tc-ui --test prepare_page"
        )
    return 0


def cmd_validate(args: argparse.Namespace) -> int:
    vendored_dir, rebuild_dir = catalog_dirs(Path(args.repo))
    vendored_en = load_object(vendored_dir / "en.json")
    rebuild_en = load_object(rebuild_dir / "en.json")

    shadowed_en = sorted(set(rebuild_en) & set(vendored_en))
    all_errs: list[str] = []
    if shadowed_en:
        all_errs.append(f"en: rebuild keys shadow vendored i18n/en.json: {shadowed_en}")

    langs = args.lang if args.lang else list(TARGET_LOCALES)
    for lang in langs:
        if lang not in TARGET_LOCALES:
            all_errs.append(f"unknown locale: {lang}")
            continue
        tr_count, pend_count, errs = validate_locale(
            vendored_en, rebuild_en, rebuild_dir, lang, strict=args.strict
        )
        if errs:
            print(f"FAIL {lang:6s}: {len(errs)} error(s)")
            for err in errs:
                print(f"  - {err}")
            all_errs.extend(errs)
        else:
            print(f"PASS {lang:6s}: {tr_count} translated, {pend_count} pending")

    return 1 if all_errs else 0


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--repo",
        default=str(default_repo_root()),
        help="Path to the repository root (default: auto-detected).",
    )
    sub = parser.add_subparsers(dest="command", required=True)

    p_status = sub.add_parser("status", help="Show translated/pending counts for all 9 locales.")
    p_status.add_argument("--strict", action="store_true", help="Exit 1 if any key is pending.")
    p_status.set_defaults(func=cmd_status)

    p_extract = sub.add_parser("extract", help="Extract pending keys for a locale.")
    p_extract.add_argument(
        "--lang",
        default="es-419",
        choices=TARGET_LOCALES,
        help="Locale whose pending list to extract (default: es-419).",
    )
    p_extract.add_argument("--out", help="Write JSON output to this file instead of stdout.")
    p_extract.add_argument(
        "--with-context",
        action="store_true",
        help="Include placeholders and sibling translated keys from the same prefix.",
    )
    p_extract.set_defaults(func=cmd_extract)

    p_apply = sub.add_parser("apply", help="Validate and apply translations from a JSON file.")
    p_apply.add_argument("lang", choices=TARGET_LOCALES, help="Target locale id.")
    p_apply.add_argument("input", help="Path to a flat JSON object of {key: translated_text}.")
    p_apply.set_defaults(func=cmd_apply)

    p_val = sub.add_parser("validate", help="Validate rebuild catalogs for one or all locales.")
    p_val.add_argument("lang", nargs="*", help="Locales to validate (default: all 9).")
    p_val.add_argument("--strict", action="store_true", help="Fail if any locale has pending keys.")
    p_val.set_defaults(func=cmd_validate)

    return parser


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    return int(args.func(args))


if __name__ == "__main__":
    raise SystemExit(main())
