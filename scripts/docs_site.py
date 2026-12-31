#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Build the docs site (https://docs.evocaslab.com/atlas/) into _site/ and check it.

Usage:
  scripts/docs_site.py build [--out _site]   render docs/site and the docs/*.md pages
  scripts/docs_site.py check [--out _site]   build into a temp dir, then fail on a page that breaks the site rules

Plain HTML and one same-origin stylesheet; no script, no inline style, no event handler, no third-party request
(HQ practices/docs-site.md and web-site-privacy-and-headers.md, "GitHub Pages: meta-CSP exception"). Standard library only.
"""

from __future__ import annotations

import argparse
import html
import posixpath
import re
import shutil
import sys
import tempfile
from html.parser import HTMLParser
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "docs" / "site"
BASE = "https://docs.evocaslab.com/atlas/"
DOCS_ROOT = "https://docs.evocaslab.com/"
REPO = "https://github.com/evocaslab/atlas"
BLOB = REPO + "/blob/main/"
TAGLINE = "Architecture, checked against the code."
DESCRIPTION = (
    "atlas keeps a repo's architecture as YAML files next to the code, checks them against the code and draws "
    "diagrams, for teams that develop with AI agents."
)
CSP = (
    "default-src 'none'; style-src 'self'; img-src 'self'; base-uri 'none'; form-action 'none'"
)

# (source file under docs/, output name, nav label, one-line summary for the index and llms.txt)
PAGES = [
    ("user-stories.md", "user-stories.html", "User stories", "What a person or agent reaches with atlas, with the checks that confirm it."),
    ("architecture.md", "architecture.html", "Architecture", "The three parts (model and CLI, diagram renderer, browser build) and the rules that keep them apart."),
    ("format.md", "format.html", "Format and CLI", "The atlas/0 model files and every evocaslab-atlas command."),
    ("extraction.md", "extraction.html", "Extraction plan", "How the code moved out of HQ into this repo."),
    ("security-scan.md", "security-scan.html", "Security scan", "The record of the static security scan."),
]
PAGE_BY_SOURCE = {src: out for src, out, _, _ in PAGES}
ASSETS = ["favicon.svg", "mark.svg", "mark-dark.svg"]


# ---------------------------------------------------------------- markdown

def slug(text: str) -> str:
    """GitHub-style heading id."""
    text = re.sub(r"[`*_]", "", text).lower()
    text = re.sub(r"[^\w\- ]", "", text)
    return text.strip().replace(" ", "-")


def rewrite_href(href: str, source: str) -> str:
    """Point a repo-relative link at the site page, or at the file on GitHub."""
    if re.match(r"^[a-z][a-z0-9+.-]*:", href) or href.startswith("#"):
        return href
    path, _, frag = href.partition("#")
    full = posixpath.normpath(posixpath.join("docs", path)) if source.startswith("docs/") else path
    suffix = "#" + frag if frag else ""
    name = posixpath.basename(full)
    if posixpath.dirname(full) == "docs" and name in PAGE_BY_SOURCE:
        return PAGE_BY_SOURCE[name] + suffix
    return BLOB + full + suffix


def inline(text: str, source: str) -> str:
    """Code spans, links and bold; everything else is escaped."""
    parts = re.split(r"(`[^`]+`)", text)
    out = []
    for part in parts:
        if part.startswith("`") and part.endswith("`") and len(part) > 1:
            out.append("<code>" + html.escape(part[1:-1], quote=False) + "</code>")
            continue
        esc = html.escape(part, quote=False)
        esc = re.sub(
            r"\[([^\]]+)\]\(([^)\s]+)\)",
            lambda m: '<a href="%s">%s</a>' % (html.escape(rewrite_href(html.unescape(m.group(2)), source)), m.group(1)),
            esc,
        )
        esc = re.sub(r"\*\*([^*]+)\*\*", r"<strong>\1</strong>", esc)
        out.append(esc)
    return "".join(out)


def split_row(line: str) -> list[str]:
    return [c.strip() for c in line.strip().strip("|").split("|")]


def markdown(text: str, source: str) -> tuple[str, str, list[tuple[int, str, str]]]:
    """A small Markdown subset to HTML. Returns (title, body, headings)."""
    lines = text.split("\n")
    body: list[str] = []
    headings: list[tuple[int, str, str]] = []
    seen: dict[str, int] = {}
    title = ""
    i = 0

    def heading_id(raw: str) -> str:
        base = slug(raw) or "section"
        n = seen.get(base, 0)
        seen[base] = n + 1
        return base if n == 0 else f"{base}-{n}"

    def list_item_start(s: str) -> re.Match[str] | None:
        return re.match(r"^(\s*)([-+*]|\d+\.)\s+(.*)$", s)

    while i < len(lines):
        line = lines[i]
        if not line.strip():
            i += 1
            continue
        m = re.match(r"^```(\S*)\s*$", line)
        if m:
            i += 1
            code = []
            while i < len(lines) and not lines[i].startswith("```"):
                code.append(lines[i])
                i += 1
            i += 1
            lang = m.group(1)
            cls = f' class="language-{html.escape(lang)}"' if lang else ""
            body.append(f"<pre><code{cls}>{html.escape(chr(10).join(code), quote=False)}</code></pre>")
            continue
        m = re.match(r"^(#{1,4})\s+(.*)$", line)
        if m:
            level, raw = len(m.group(1)), m.group(2).strip()
            if level == 1:
                title = re.sub(r"[`]", "", raw)
                body.append(f"<h1>{inline(raw, source)}</h1>")
            else:
                hid = heading_id(raw)
                headings.append((level, hid, raw))
                body.append(
                    f'<h{level} id="{hid}">{inline(raw, source)} '
                    f'<a class="anchor" href="#{hid}" aria-label="Link to this section">#</a></h{level}>'
                )
            i += 1
            continue
        if line.startswith("|") and i + 1 < len(lines) and re.match(r"^\|[\s:|-]+\|\s*$", lines[i + 1]):
            head = split_row(line)
            i += 2
            rows = []
            while i < len(lines) and lines[i].startswith("|"):
                rows.append(split_row(lines[i]))
                i += 1
            t = ["<div class=\"table\"><table><thead><tr>"]
            t += [f"<th scope=\"col\">{inline(c, source)}</th>" for c in head]
            t.append("</tr></thead><tbody>")
            for r in rows:
                t.append("<tr>" + "".join(f"<td>{inline(c, source)}</td>" for c in r) + "</tr>")
            t.append("</tbody></table></div>")
            body.append("".join(t))
            continue
        if list_item_start(line):
            items: list[tuple[int, str, list[str]]] = []
            while i < len(lines):
                lm = list_item_start(lines[i])
                if lm:
                    items.append((len(lm.group(1)), lm.group(2), [lm.group(3)]))
                elif lines[i].strip() and lines[i].startswith(" ") and items:
                    items[-1][2].append(lines[i].strip())
                else:
                    break
                i += 1
            body.append(render_list(items, source))
            continue
        para = [line.strip()]
        i += 1
        while i < len(lines) and lines[i].strip() and not re.match(r"^(```|#{1,4}\s|\|)", lines[i]) and not list_item_start(lines[i]):
            para.append(lines[i].strip())
            i += 1
        body.append(f"<p>{inline(' '.join(para), source)}</p>")
    return title, "\n".join(body), headings


def render_list(items: list[tuple[int, str, list[str]]], source: str) -> str:
    out: list[str] = []
    stack: list[tuple[int, str]] = []  # (indent, tag)
    for indent, marker, text in items:
        tag = "ol" if marker[0].isdigit() else "ul"
        while stack and indent < stack[-1][0]:
            out.append(f"</li></{stack.pop()[1]}>")
        if not stack or indent > stack[-1][0]:
            out.append(f"<{tag}>")
            stack.append((indent, tag))
        else:
            out.append("</li>")
        out.append("<li>" + inline(" ".join(text), source))
    while stack:
        out.append(f"</li></{stack.pop()[1]}>")
    return "".join(out)


# ---------------------------------------------------------------- page shell

def nav_links(current: str) -> str:
    links = [("index.html", "Start")] + [(out, label) for _, out, label, _ in PAGES]
    parts = []
    for href, label in links:
        cur = ' aria-current="page"' if href == current else ""
        parts.append(f'<a href="{href}"{cur}>{label}</a>')
    return "\n".join(parts)


def shell(*, name: str, title: str, description: str, body: str) -> str:
    url = BASE + ("" if name == "index.html" else name)
    full_title = f"atlas: {TAGLINE}" if name == "index.html" else f"{title} | atlas"
    d = html.escape(description)
    t = html.escape(full_title)
    return f"""<!doctype html>
<html lang="en">
<head>
<meta http-equiv="Content-Security-Policy" content="{html.escape(CSP)}">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="referrer" content="strict-origin-when-cross-origin">
<title>{t}</title>
<meta name="description" content="{d}">
<meta name="color-scheme" content="light dark">
<link rel="canonical" href="{url}">
<link rel="icon" href="favicon.svg" type="image/svg+xml">
<link rel="stylesheet" href="site.css">
<meta property="og:type" content="website">
<meta property="og:site_name" content="atlas">
<meta property="og:title" content="{t}">
<meta property="og:description" content="{d}">
<meta property="og:url" content="{url}">
<meta name="twitter:card" content="summary">
</head>
<body>
<a class="skip" href="#main">Skip to content</a>
<header class="top">
<div class="bar">
<a class="brand" href="index.html"><picture><source media="(prefers-color-scheme: dark)" srcset="mark-dark.svg"><img src="mark.svg" alt="" width="28" height="28"></picture><span>atlas</span></a>
<span class="crumb"><a href="{DOCS_ROOT}">EvoCASLab docs</a> <span aria-hidden="true">›</span> atlas</span>
<a class="repo" href="{REPO}">Source on GitHub</a>
</div>
<nav aria-label="Pages">
{nav_links(name)}
</nav>
</header>
<main id="main">
{body}
</main>
<footer>
<p><a href="{DOCS_ROOT}">Back to all projects</a> · <a href="{REPO}/blob/main/LICENSE-MIT">Licence: MIT or Apache-2.0</a> (docs CC BY 4.0) · <a href="{REPO}/blob/main/SECURITY.md">Security policy</a> · <a href="{REPO}/blob/main/CHANGELOG.md">Changelog</a> · <a href="{REPO}/releases">Releases</a></p>
</footer>
</body>
</html>
"""


def toc_html(headings: list[tuple[int, str, str]]) -> str:
    h2 = [(hid, raw) for lvl, hid, raw in headings if lvl == 2]
    if len(h2) < 3:
        return ""
    items = "".join(f'<li><a href="#{hid}">{inline(raw, "")}</a></li>' for hid, raw in h2)
    return f'<nav class="toc" aria-label="On this page"><strong>On this page</strong><ul>{items}</ul></nav>\n'


# ---------------------------------------------------------------- build

def build(out: Path) -> None:
    if out.exists():
        shutil.rmtree(out)
    out.mkdir(parents=True)
    shutil.copy(SRC / "site.css", out / "site.css")
    for asset in ASSETS:
        shutil.copy(ROOT / "branding" / asset, out / asset)

    first_run = (SRC / "first-run.txt").read_text(encoding="utf-8").rstrip("\n")
    index_body = (SRC / "index.body.html").read_text(encoding="utf-8")
    page_list = "".join(
        f'<li><a href="{o}">{html.escape(label)}</a>: {html.escape(summary)}</li>' for _, o, label, summary in PAGES
    )
    index_body = index_body.replace("{{first-run}}", html.escape(first_run, quote=False)).replace("{{pages}}", page_list)
    (out / "index.html").write_text(
        shell(name="index.html", title="atlas", description=DESCRIPTION, body=index_body), encoding="utf-8"
    )

    for src, name, label, summary in PAGES:
        text = (ROOT / "docs" / src).read_text(encoding="utf-8")
        title, body, headings = markdown(text, "docs/" + src)
        edit = f'<p class="edit"><a href="{BLOB}docs/{src}">This page as a file in the repo</a></p>'
        (out / name).write_text(
            shell(
                name=name,
                title=title or label,
                description=summary,
                body=body.replace("</h1>", "</h1>\n" + toc_html(headings), 1) + edit,
            ),
            encoding="utf-8",
        )

    page_404 = (
        shell(
            name="404.html",
            title="Page not found",
            description="This page does not exist. Go back to the atlas docs.",
            body='<h1>Page not found</h1><p>There is no page at this address. Start from the <a href="index.html">atlas docs</a>, '
            f'or go back to <a href="{DOCS_ROOT}">all EvoCASLab projects</a>.</p>',
        ).replace(f'<link rel="canonical" href="{BASE}404.html">\n', "")
    )
    # A 404 is served at any depth, so its relative links become absolute.
    page_404 = re.sub(r'(href|src|srcset)="(?!https://|#)([^"]+)"', lambda m: f'{m.group(1)}="{BASE}{m.group(2)}"', page_404)
    (out / "404.html").write_text(page_404, encoding="utf-8")

    urls = [BASE] + [BASE + n for _, n, _, _ in PAGES]
    (out / "sitemap.xml").write_text(
        '<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n'
        + "".join(f"  <url><loc>{u}</loc></url>\n" for u in urls)
        + "</urlset>\n",
        encoding="utf-8",
    )
    (out / "robots.txt").write_text(f"User-agent: *\nAllow: /\n\nSitemap: {BASE}sitemap.xml\n", encoding="utf-8")
    llms = [
        f"# atlas\n\n> {DESCRIPTION}\n",
        f"Status: early, format `atlas/0`; ready binaries on [GitHub Releases]({REPO}/releases) or install from source (nothing is on a package registry yet).\n",
        "## Docs\n",
    ]
    llms.append(f"- [Start]({BASE}): what atlas is, install, a first run, tasks, exit codes")
    llms += [f"- [{label}]({BASE}{name}): {summary}" for _, name, label, summary in PAGES]
    llms += ["", "## Source", "", f"- [Repository]({REPO})", f"- [Agent skill]({BLOB}skills/atlas/SKILL.md)", ""]
    (out / "llms.txt").write_text("\n".join(llms), encoding="utf-8")


# ---------------------------------------------------------------- check

class Scan(HTMLParser):
    def __init__(self) -> None:
        super().__init__()
        self.errors: list[str] = []
        self.refs: list[str] = []
        self.ids: set[str] = set()
        self.first_head_tag: str | None = None
        self.in_head = False

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        a = {k: (v or "") for k, v in attrs}
        if tag == "head":
            self.in_head = True
        elif self.in_head and self.first_head_tag is None:
            self.first_head_tag = a.get("http-equiv", "").lower() if tag == "meta" else tag
        if tag == "script":
            self.errors.append("script element")
        if tag == "style":
            self.errors.append("inline style element")
        if "style" in a:
            self.errors.append("inline style attribute")
        for k in a:
            if k.startswith("on"):
                self.errors.append(f"event handler attribute {k}")
        if "id" in a:
            self.ids.add(a["id"])
        for k in ("href", "src", "srcset"):
            if k in a:
                self.refs.append(a[k])

    def handle_endtag(self, tag: str) -> None:
        if tag == "head":
            self.in_head = False


def check_svg(path: Path) -> list[str]:
    text = path.read_text(encoding="utf-8")
    bad = []
    if re.search(r"<script|foreignObject|<!DOCTYPE|<!ENTITY", text, re.I):
        bad.append("script, foreignObject or DOCTYPE")
    if re.search(r"\son\w+\s*=", text):
        bad.append("event handler")
    if re.search(r"(?:href|src)\s*=\s*[\"'](?!#)", text) or re.search(r"url\(\s*[\"']?(?!#)", text):
        bad.append("outside reference")
    return [f"{path.name}: {b}" for b in bad]


def check_html(name: str, text: str, site: Path) -> list[str]:
    scan = Scan()
    scan.feed(text)
    errs = [f"{name}: {e}" for e in scan.errors]
    if scan.first_head_tag != "content-security-policy":
        errs.append(f"{name}: the CSP meta is not the first tag in head")
    if not re.search(r"<html lang=\"[a-z-]+\"", text):
        errs.append(f"{name}: no lang")
    for need in ('<title>', 'name="description"', 'rel="icon"', 'property="og:title"', 'property="og:description"'):
        if need not in text:
            errs.append(f"{name}: missing {need}")
    if name != "404.html" and 'rel="canonical" href="https://docs.evocaslab.com/atlas/' not in text:
        errs.append(f"{name}: no canonical on the docs URL")
    if re.search(r"github\.io\b", text):
        errs.append(f"{name}: links a github.io URL")
    for ref in scan.refs:
        if ref.startswith(("http://",)):
            errs.append(f"{name}: plain http link {ref}")
        if ref.startswith("https://") or ref.startswith("#") or not ref:
            continue
        target = ref.split("#")[0]
        if target and not (site / target).exists():
            errs.append(f"{name}: broken local link {ref}")
    for ref in scan.refs:
        if "#" in ref and not ref.startswith("https://") and ref.split("#")[0]:
            page, frag = ref.split("#", 1)
            if page.endswith(".html") and (site / page).exists():
                sub = Scan()
                sub.feed((site / page).read_text(encoding="utf-8"))
                if frag not in sub.ids:
                    errs.append(f"{name}: no anchor #{frag} in {page}")
        elif ref.startswith("#") and ref[1:] not in scan.ids:
            errs.append(f"{name}: no anchor {ref}")
    return errs


def check_site(site: Path) -> list[str]:
    errs: list[str] = []
    for page in sorted(site.glob("*.html")):
        errs += check_html(page.name, page.read_text(encoding="utf-8"), site)
    for svg in sorted(site.glob("*.svg")):
        errs += check_svg(svg)
    for need in ("index.html", "404.html", "llms.txt", "sitemap.xml", "robots.txt", "site.css", "favicon.svg"):
        if not (site / need).exists():
            errs.append(f"missing {need}")
    llms_text = (site / "llms.txt").read_text(encoding="utf-8").lower() if (site / "llms.txt").exists() else ""
    if "no release yet" in llms_text:
        errs.append("llms.txt says no release yet")
    css = (site / "site.css").read_text(encoding="utf-8") if (site / "site.css").exists() else ""
    if re.search(r"@import|url\(\s*[\"']?https?:", css):
        errs.append("site.css fetches another origin")
    return errs


def selftest() -> list[str]:
    """The checker must reject each forbidden construct."""
    good_head = '<!doctype html><html lang="en"><head><meta http-equiv="Content-Security-Policy" content="x">'
    cases = {
        "inline script": good_head + "<title>t</title></head><body><script>1</script></body></html>",
        "inline style": good_head + "<title>t</title></head><body><p style=\"color:red\">x</p></body></html>",
        "style element": good_head + "<title>t</title><style>p{}</style></head><body></body></html>",
        "event handler": good_head + "<title>t</title></head><body><a onclick=\"x()\">x</a></body></html>",
        "csp not first": '<!doctype html><html lang="en"><head><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="x"></head></html>',
    }
    problems = []
    with tempfile.TemporaryDirectory() as tmp:
        for label, text in cases.items():
            if not Scan_errors(text):
                problems.append(f"checker did not reject: {label}")
        bad_svg = Path(tmp) / "bad.svg"
        bad_svg.write_text('<svg xmlns="http://www.w3.org/2000/svg"><script>1</script></svg>', encoding="utf-8")
        if not check_svg(bad_svg):
            problems.append("checker did not reject an svg with a script")
    return problems


def Scan_errors(text: str) -> list[str]:  # noqa: N802 - small helper for the self test
    scan = Scan()
    scan.feed(text)
    errs = list(scan.errors)
    if scan.first_head_tag != "content-security-policy":
        errs.append("csp not first")
    return errs


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("command", choices=["build", "check"])
    ap.add_argument("--out", default="_site", help="output folder for build (default _site)")
    args = ap.parse_args()
    if args.command == "build":
        build(ROOT / args.out)
        print(f"built {args.out}/")
        return 0
    with tempfile.TemporaryDirectory() as tmp:
        site = Path(tmp) / "_site"
        build(site)
        errs = check_site(site) + selftest()
    for e in errs:
        print("docs-site: " + e, file=sys.stderr)
    if errs:
        return 1
    print("docs-site: ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())
