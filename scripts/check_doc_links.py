#!/usr/bin/env python3
"""Check relative Markdown links and repository paths in documentation."""

from __future__ import annotations

import re
import sys
import urllib.parse
from pathlib import Path

LINK_RE = re.compile(r"!?\[[^\]]*\]\(([^)\s]+)(?:\s+\"[^\"]*\")?\)")
CODE_RE = re.compile(r"`([^`\n]+)`")
FENCE_RE = re.compile(r"```.*?```", re.DOTALL)
SKIPPED_PREFIXES = ("http://", "https://", "mailto:", "tel:", "file:", "#")
SKIPPED_DIRS = {".git", "target", "build", "__pycache__"}
REPO_PATH_PREFIXES = (
    "crates/",
    "docs/",
    "resources/",
    "runtime/",
    "scripts/",
    ".github/",
)
ROOT = Path(__file__).resolve().parent.parent


def documentation_files() -> list[Path]:
    return sorted(
        path
        for path in ROOT.rglob("*.md")
        if not any(part in SKIPPED_DIRS for part in path.relative_to(ROOT).parts)
    )


def main() -> int:
    broken: list[str] = []
    for file in documentation_files():
        text = file.read_text(encoding="utf-8")
        without_fences = FENCE_RE.sub("", text)
        for match in LINK_RE.finditer(without_fences):
            target = match.group(1).strip("<>")
            if not target or target.startswith(SKIPPED_PREFIXES):
                continue
            target = urllib.parse.unquote(target.split("#", 1)[0])
            if not target:
                continue
            resolved = (file.parent / target).resolve()
            if not resolved.exists():
                broken.append(f"{file.relative_to(ROOT)}: {match.group(1)}")
        for match in CODE_RE.finditer(without_fences):
            token = match.group(1).strip().rstrip(".,;:")
            if not token.startswith(REPO_PATH_PREFIXES):
                continue
            if any(marker in token for marker in (" ", "<", ">", "*", "#")):
                continue
            candidate = ROOT / token.rstrip("/")
            if not candidate.exists():
                broken.append(f"{file.relative_to(ROOT)}: `{token}`")
    if broken:
        print("Broken relative Markdown links or repository paths:", file=sys.stderr)
        for item in broken:
            print(f"  {item}", file=sys.stderr)
        return 1
    print("All relative Markdown links and repository paths resolve.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
