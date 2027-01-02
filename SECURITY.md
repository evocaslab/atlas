# Security policy

## Supported versions

Only the latest release (the newest `v*` tag) gets fixes.

## Reporting a vulnerability

Report it privately through GitHub: **Security** tab → **Report a vulnerability**
(<https://github.com/evocaslab/atlas/security/advisories/new>). Do not open a public issue for it. If you cannot use
GitHub, email **[security@evocaslab.com](mailto:security@evocaslab.com)**.

Include what you found, how to reproduce it and the version. A first answer comes within a week.

## Model files and local files

A diagram model file can name files to embed (`example_file`, `images`, `attachments`). The tool reads them from the
paths given, also absolute ones and ones outside the model's folder, and puts their content into the output. Render
only model files you trust, and look at a model from someone else before you share what it rendered.

## Static scans

The last static security scan and its findings: [security scan record](docs/security-scan.md).
