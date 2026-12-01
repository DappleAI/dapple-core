#!/usr/bin/env python3
"""Check every link in the built documentation site.

    python3 docs/site/check_links.py SITE_DIR [BASE_PATH]

Follows each relative link (and each absolute link under BASE_PATH) in the
pages' main content to a file in SITE_DIR, and checks that any #fragment
names an element on the target page. External links are not fetched.
Exits 1 if anything is broken.
"""

import html
import os
import re
import sys
import urllib.parse
from collections import defaultdict

SKIP_PAGES = {"print.html", "toc.html", "404.html"}


def main() -> int:
    if len(sys.argv) not in (2, 3):
        print(__doc__.strip(), file=sys.stderr)
        return 2
    root = os.path.abspath(sys.argv[1])
    base = sys.argv[2] if len(sys.argv) == 3 else "/"
    ids: dict[str, set[str]] = {}

    def anchors(path: str) -> set[str]:
        if path not in ids:
            with open(path, encoding="utf-8", errors="ignore") as f:
                text = f.read()
            ids[path] = set(re.findall(r'\b(?:id|name)="([^"]+)"', text))
        return ids[path]

    broken: dict[str, list[str]] = defaultdict(list)
    for directory, _, files in os.walk(root):
        for name in files:
            if not name.endswith(".html") or name in SKIP_PAGES:
                continue
            page = os.path.join(directory, name)
            with open(page, encoding="utf-8", errors="ignore") as f:
                text = f.read()
            main_match = re.search(r"<main>(.*)</main>", text, re.S)
            body = main_match.group(1) if main_match else text
            for href in re.findall(r'<a\s[^>]*href="([^"]+)"', body):
                href = html.unescape(href)
                if re.match(r"^(https?:|mailto:|javascript:)", href):
                    continue
                url, _, fragment = href.partition("#")
                if url.startswith("/"):
                    if not url.startswith(base):
                        broken[page].append(f"{href} (outside {base})")
                        continue
                    target = os.path.join(root, urllib.parse.unquote(url[len(base):]))
                elif url == "":
                    target = page
                else:
                    target = os.path.normpath(
                        os.path.join(directory, urllib.parse.unquote(url))
                    )
                if os.path.isdir(target):
                    target = os.path.join(target, "index.html")
                if not os.path.exists(target):
                    broken[page].append(href)
                elif fragment and target.endswith(".html") and fragment not in anchors(target):
                    broken[page].append(f"{href} (no such anchor)")

    total = sum(len(v) for v in broken.values())
    for page in sorted(broken):
        print(os.path.relpath(page, root))
        for href in broken[page]:
            print(f"    {href}")
    print(f"{total} broken link(s)")
    return 1 if total else 0


if __name__ == "__main__":
    sys.exit(main())
