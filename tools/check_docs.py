"""Check repository documentation without network requests or third-party packages.

Checks UTF-8, final newlines, trailing whitespace, fenced-block balance, and
inline relative Markdown file links. External URLs and heading fragments are
not validated. This is a documentation check, not an application test suite.
"""

from pathlib import Path
import re
import subprocess
import sys
from urllib.parse import unquote, urlsplit


INLINE_LINK = re.compile(r"!?\[[^\]\n]*\]\(([^\s)]+)\)")


def inspect_document(path: Path, root: Path) -> list[str]:
    """Return actionable errors without modifying the file or following links."""
    label = path.relative_to(root).as_posix()
    errors: list[str] = []
    try:
        raw = path.read_bytes()
        content = raw.decode("utf-8")
    except (OSError, UnicodeDecodeError) as exc:
        return [f"{label}: cannot read UTF-8: {exc}"]
    if not raw.endswith(b"\n"):
        errors.append(f"{label}: missing final newline")
    fence_char = ""
    fence_size = 0
    for number, line in enumerate(content.splitlines(), start=1):
        prefix = f"{label}:{number}"
        if line.rstrip() != line:
            errors.append(f"{prefix}: trailing whitespace")
        stripped = line.lstrip()
        fence = re.match(r"(`{3,}|~{3,})(.*)$", stripped)
        if fence:
            marker, suffix = fence.groups()
            if not fence_char:
                fence_char, fence_size = marker[0], len(marker)
            elif marker[0] == fence_char and len(marker) >= fence_size and not suffix.strip():
                fence_char, fence_size = "", 0
            continue
        if fence_char:
            continue
        for target in INLINE_LINK.findall(line):
            parsed = urlsplit(target)
            if parsed.scheme or parsed.netloc or not parsed.path:
                continue
            resolved = (path.parent / unquote(parsed.path)).resolve()
            if not resolved.is_relative_to(root):
                errors.append(f"{prefix}: local link escapes repository: {target}")
            elif not resolved.exists():
                errors.append(f"{prefix}: missing local link: {target}")
    if fence_char:
        errors.append(f"{label}: unclosed fenced block")
    return errors


def main() -> int:
    root = Path(__file__).resolve().parent.parent
    try:
        result = subprocess.run(
            ["git", "ls-files", "--cached", "--others", "--exclude-standard", "-z"],
            cwd=root,
            check=True,
            capture_output=True,
        )
    except (OSError, subprocess.CalledProcessError) as exc:
        print(f"Cannot enumerate repository files: {exc}", file=sys.stderr)
        return 1
    names = sorted(set(result.stdout.decode("utf-8").split("\0")) - {""})
    paths = [root / name for name in names if name.endswith(".md")]
    errors = [error for path in paths for error in inspect_document(path, root)]
    if errors:
        print("\n".join(errors), file=sys.stderr)
        return 1
    print(f"Passed documentation checks for {len(paths)} Markdown files.")
    print("External URLs, heading fragments and application behavior were not tested.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
