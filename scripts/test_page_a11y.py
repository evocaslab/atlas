#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Tests of page_a11y.py: one broken page per rule, then the committed golden pages.

Usage: scripts/test_page_a11y.py
"""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

sys.dont_write_bytecode = True  # no scripts/__pycache__ in the checkout
sys.path.insert(0, str(Path(__file__).resolve().parent))
from page_a11y import findings

FIXTURES = Path(__file__).resolve().parent.parent / "crates/diagram/tests/fixtures"
CSS = "<style>@media (prefers-reduced-motion:reduce){*{animation:none}}</style>"


def page(body: str = "", *, html: str = '<html lang="en">', head: str = "<title>T</title>" + CSS) -> str:
    return f"<!doctype html>{html}<head>{head}</head><body><main><h1>T</h1>{body}</main></body></html>"


class Rules(unittest.TestCase):
    def finds(self, text: str, *expected: str) -> None:
        self.assertEqual(findings(text), list(expected))

    def test_a_good_page_has_no_findings(self) -> None:
        self.finds(
            page(
                '<button aria-label="Zoom in">+</button><button>1:1</button><button><svg><title>Save</title></svg></button>'
                '<label>Search <input type="search"></label><label for="a">Name</label><input id="a">'
                '<select title="Scale"><option>1</option></select><input type="hidden">'
                '<div role="dialog" aria-labelledby="h"><h2 id="h">Edit</h2></div>'
            )
        )

    def test_language_and_title(self) -> None:
        self.finds(page(html="<html>"), "<html> has no lang")
        self.finds(page(head=CSS), "no <title>")
        self.finds(page("<svg><title>Not the page title</title></svg>", head=CSS), "no <title>")

    def test_main_and_heading(self) -> None:
        bare = f'<html lang="en"><head><title>T</title>{CSS}</head><body></body></html>'
        self.finds(bare, "no <main> landmark", "no <h1>")

    def test_ids(self) -> None:
        self.finds(page('<p id="a"></p><p id="a"></p>'), 'id "a" is used 2 times')
        self.finds(page('<p aria-controls="gone"></p>'), 'aria-controls names a missing id: "gone"')
        self.finds(page('<p id="a" aria-describedby="a b"></p>'), 'aria-describedby names a missing id: "b"')

    def test_controls_without_a_name(self) -> None:
        self.finds(page('<button id="x"></button>'), '<button id="x"> has no name')
        self.finds(page('<button><svg aria-hidden="true"><title>Save</title></svg></button>'), "<button> has no name")
        self.finds(page("<button><b hidden>Save</b></button>"), "<button> has no name")
        self.finds(page('<input id="q" placeholder="name">'), '<input id="q"> has no name')
        self.finds(page("<select><option>One</option></select>"), "<select> has no name")
        self.finds(page("<label><select><option>One</option></select></label>"), "<select> has no name")
        self.finds(page("<textarea>text</textarea>"), "<textarea> has no name")
        self.finds(page('<button aria-labelledby="gone">Save</button>'), 'aria-labelledby names a missing id: "gone"')

    def test_a_symbol_is_not_a_name_even_with_a_title(self) -> None:
        self.finds(page('<button title="Undo">↶</button>'), '<button> has no name in words: "↶"')
        self.finds(page('<button aria-label="Undo">↶</button>'))

    def test_named_regions(self) -> None:
        for role in ("dialog", "region", "toolbar"):
            self.finds(page(f'<div role="{role}">x</div>'), f'<div role="{role}"> has no name')

    def test_reduced_motion(self) -> None:
        self.finds(page(head="<title>T</title>"), "no prefers-reduced-motion rule")

    def test_a_focus_style_keeps_an_outline(self) -> None:
        lost = "<style>a:focus-visible{outline:none;box-shadow:0 0 0 3px blue}</style>"
        self.finds(page(lost), "focus style without an outline: a:focus-visible")
        self.finds(page("<style>.n:focus{outline:none}.n:focus-visible{outline:2px solid blue}</style>"))


class GoldenPages(unittest.TestCase):
    def test_golden_pages_have_no_findings(self) -> None:
        pages = sorted(FIXTURES.glob("golden-page*.html"))
        self.assertGreaterEqual(len(pages), 3)
        for path in pages:
            with self.subTest(page=path.name):
                self.assertEqual(findings(path.read_text(encoding="utf-8")), [])


if __name__ == "__main__":
    unittest.main()
