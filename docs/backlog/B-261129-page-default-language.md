---
id: B-261129-page-default-language
status: todo
requested: 2026-11-29
area: code
size: m
priority: -3
request: R-2611290034-f95d
---

# Interactive page defaults to Ukrainian UI text

The page's built-in texts (buttons, dialogs, glossary title in `html.rs`, `flow_page.html`, `i18n.js`) are
Ukrainian unless the model says `lang: en`. For a public tool the default should be English, with Ukrainian as
one translation.

**Done when.** A model without `lang` renders English texts; `lang: uk` keeps today's page; goldens regenerated.
