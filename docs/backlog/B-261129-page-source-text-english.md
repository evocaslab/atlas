---
id: B-261129-page-source-text-english
status: todo
requested: 2026-11-29
area: code
size: m
priority: -5
request: R-2611290034-f95d
---

# Page controls: English as the source text, Ukrainian as the translation

Since B-261129-page-default-language a model without `lang:` gets an English page, but only at run time: the markup
in `html.rs` and the strings in the page script are still Ukrainian, and `i18n.js` rewrites them to English after
load. A reader without script (a crawler, a saved copy opened without JS, a screen reader before the pass runs) and
the golden `golden-page.html` still see Ukrainian control text.

Flip the source: write the toolbar, panel and dialog texts in English and turn the `EN` dictionary into a `UK` one,
so the dictionary pass runs only for Ukrainian.

**Done when.** `golden-page.html` (no `lang`) holds English control text in the markup; `golden-page-uk.html`
still shows Ukrainian after the pass (a test of the dictionary covers every former key); page size budget in
`interactive.rs` still holds.
