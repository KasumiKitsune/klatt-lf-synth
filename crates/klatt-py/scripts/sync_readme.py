#!/usr/bin/env python3
"""Sync root README.md into crates/klatt-py/README.md with absolute GitHub URLs."""

from __future__ import annotations

import argparse
from pathlib import Path
import re
import sys

GITHUB_RAW_BASE = "https://raw.githubusercontent.com/KasumiKitsune/klatt-lf-synth/main"
GITHUB_BLOB_BASE = "https://github.com/KasumiKitsune/klatt-lf-synth/blob/main"
GITHUB_TREE_BASE = "https://github.com/KasumiKitsune/klatt-lf-synth/tree/main"
ASSET_EXT_RE = re.compile(r"\.(svg|png|jpe?g|gif|webp|ico|avif|bmp|mp3|wav|ogg)$", re.IGNORECASE)

SRCSET_ATTR_RE = re.compile(r"\b(srcset\s*=\s*)([\"'])([^\"']+)\2", re.IGNORECASE)
SRC_HREF_ATTR_RE = re.compile(r"\b(src|href)(\s*=\s*)([\"'])(\./[^\"']+)\3", re.IGNORECASE)
MD_IMAGE_RE = re.compile(r"(!\[[^\]]*\]\(\s*)(\./[^)\s]+)([^)]*\))")
MD_LINK_RE = re.compile(r"(\]\(\s*)(\./[^)\s]+)([^)]*\))")
INLINE_CODE_RE = re.compile(r"(`+[^`]*`+)")
OPEN_BACKTICK_FENCE_RE = re.compile(r"^\s{0,3}(`{3,})[^`]*$")
OPEN_TILDE_FENCE_RE = re.compile(r"^\s{0,3}(~{3,}).*$")
LINE_SPLIT_RE = re.compile(r"(\r?\n)")

CRATE_DIR = Path(__file__).resolve().parent.parent
REPO_ROOT = CRATE_DIR.parent.parent


def resolve_relative_target(raw_target: str, repo_root: Path, *, is_asset: bool = False) -> str:
    if not raw_target.startswith("./"):
        return raw_target
    suffix_match = re.search(r"[?#]", raw_target)
    if suffix_match:
        path_part = raw_target[: suffix_match.start()]
        suffix = raw_target[suffix_match.start() :]
    else:
        path_part = raw_target
        suffix = ""

    rel_path = path_part[2:]
    if not rel_path:
        return raw_target

    if is_asset or ASSET_EXT_RE.search(rel_path):
        return f"{GITHUB_RAW_BASE}/{rel_path}{suffix}"

    fs_path = (repo_root / rel_path.rstrip("/")).resolve()
    if rel_path.endswith("/") or (fs_path.exists() and fs_path.is_dir()):
        return f"{GITHUB_TREE_BASE}/{rel_path}{suffix}"

    return f"{GITHUB_BLOB_BASE}/{rel_path}{suffix}"


def _rewrite_non_code_segment(segment: str, repo_root: Path) -> str:
    def _replace_srcset(match: re.Match[str]) -> str:
        prefix, quote, value = match.group(1), match.group(2), match.group(3)
        rewritten = ",".join(
            re.sub(
                r"^(\s*)(\./\S+)",
                lambda m: f"{m.group(1)}{resolve_relative_target(m.group(2), repo_root, is_asset=True)}",
                candidate,
            )
            for candidate in value.split(",")
        )
        return f"{prefix}{quote}{rewritten}{quote}"

    out = SRCSET_ATTR_RE.sub(_replace_srcset, segment)
    out = SRC_HREF_ATTR_RE.sub(
        lambda m: (
            f"{m.group(1)}{m.group(2)}{m.group(3)}"
            f"{resolve_relative_target(m.group(4), repo_root, is_asset=m.group(1).lower() == 'src')}"
            f"{m.group(3)}"
        ),
        out,
    )
    out = MD_IMAGE_RE.sub(
        lambda m: f"{m.group(1)}{resolve_relative_target(m.group(2), repo_root, is_asset=True)}{m.group(3)}",
        out,
    )
    out = MD_LINK_RE.sub(
        lambda m: f"{m.group(1)}{resolve_relative_target(m.group(2), repo_root, is_asset=False)}{m.group(3)}",
        out,
    )
    return out


def _rewrite_line_outside_inline_code(line: str, repo_root: Path) -> str:
    tokens = INLINE_CODE_RE.split(line)
    for idx in range(0, len(tokens), 2):
        tokens[idx] = _rewrite_non_code_segment(tokens[idx], repo_root)
    return "".join(tokens)


def rewrite_readme_relative_urls(markdown: str, repo_root: Path = REPO_ROOT) -> str:
    parts = LINE_SPLIT_RE.split(markdown)
    fence_char: str | None = None
    fence_len = 0

    for idx in range(0, len(parts), 2):
        line = parts[idx]
        if fence_char is None:
            open_match = OPEN_BACKTICK_FENCE_RE.match(line) or OPEN_TILDE_FENCE_RE.match(line)
            if open_match:
                fence_char = open_match.group(1)[0]
                fence_len = len(open_match.group(1))
                continue
            parts[idx] = _rewrite_line_outside_inline_code(line, repo_root)
        else:
            if re.match(rf"^\s{{0,3}}{re.escape(fence_char)}{{{fence_len},}}\s*$", line):
                fence_char = None
                fence_len = 0

    return "".join(parts)


def sync_pypi_readme(repo_root: Path = REPO_ROOT, output_path: Path | None = None) -> Path:
    src = repo_root / "README.md"
    dst = output_path or (repo_root / "crates" / "klatt-py" / "README.md")
    rewritten = rewrite_readme_relative_urls(src.read_text(encoding="utf-8"), repo_root)
    dst.write_text(rewritten, encoding="utf-8", newline="\n")
    return dst


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Sync root README.md into crates/klatt-py/README.md.")
    parser.add_argument("--repo-root", type=Path, default=REPO_ROOT)
    parser.add_argument("--output", type=Path, default=None)
    parser.add_argument("--check", action="store_true", help="Exit non-zero if target README is out of sync.")
    args = parser.parse_args(argv)

    repo_root = args.repo_root.resolve()
    dst = args.output.resolve() if args.output else (repo_root / "crates" / "klatt-py" / "README.md")
    expected = rewrite_readme_relative_urls((repo_root / "README.md").read_text(encoding="utf-8"), repo_root)

    if args.check:
        if not dst.exists() or dst.read_text(encoding="utf-8") != expected:
            print(f"README out of sync: {dst}", file=sys.stderr)
            return 1
        return 0

    dst.write_text(expected, encoding="utf-8", newline="\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
