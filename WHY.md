# Why atlas

Architecture diagrams go stale as soon as someone renames a service or splits a crate. Nobody notices until a new
teammate or a coding agent reads the wrong map. `atlas` keeps the architecture as YAML files next to the code, fails a
check when the files name something the code no longer has, and draws the diagrams from the same model.

## When not to use it

- Your repository has no Cargo workspace or Compose files, and you do not want to write the model by hand.
- You need rules between classes or packages, such as layers or import cycles. Use a code analyzer.
- You want one diagram in a README and do not mind updating it by hand.
- You need a stable model format. `atlas/0` may still change.

## Compared with

Checked on 2026-12-31.

| Alternative | Best at | Pick it instead when |
| --- | --- | --- |
| [Architecture Check](https://github.com/EnWithAI/architecture-check) | Drift between a Structurizr DSL or CALM model and compose, Docker, Kubernetes and JS/TS imports, offline (early release) | Your code is JavaScript or TypeScript, or your model is already in Structurizr DSL or CALM |
| [LikeC4](https://github.com/likec4/likec4) | Live interactive diagrams from its own modeling language; [Erode](https://likec4.dev/tooling/community/erode/), an experimental add-on, looks for drift in code changes with AI | You want a live preview and a published diagram site more than a fixed check |
| [Structurizr](https://github.com/structurizr/structurizr) | C4 views from one DSL file, with `validate` and `inspect` for the model (`structurizr/cli` is archived; its commands moved here) | Your team works by the C4 model and its tools |
| [Archyl](https://www.archyl.com/) | A hosted service that draws C4 maps from connected repositories and keeps them in sync | You want the map made for you and may send your code to a service |
| [ArchUnit](https://github.com/TNG/ArchUnit) | Package and layer rules as Java tests | The rules that matter are inside one Java code base |
| [D2](https://github.com/d2lang/d2) | Text to diagram, any kind | You need drawings and no model to check |

Mermaid inside Markdown is also enough for a small diagram, and `evocaslab-atlas export mermaid` writes it from the model.

Two parts are why `atlas` exists. It checks source tags of the model (Cargo crates, Compose services, folders, files,
systemd units) against the repository with fixed rules and an exit code, without AI and without a service. And the same
binary draws the views and answers questions such as what a change can break (`query impact`). Architecture Check is
close on the first part; compare it first if your code is JavaScript or TypeScript. Its findings can be written as
SARIF, which `atlas` cannot do yet. SQL table tags are drafted by
`init` but not checked yet.

## What stays out

`atlas` reads the repository, checks the model, answers queries, and renders or exports diagrams. Hosting a diagram
server, finding drift with AI and import rules inside one language belong to other tools.

## Sources

Opened on 2026-12-31:

- [Architecture Check README](https://github.com/EnWithAI/architecture-check).
- [LikeC4 README](https://github.com/likec4/likec4), [CLI](https://likec4.dev/tooling/cli/) and
  [Erode](https://likec4.dev/tooling/community/erode/).
- [Structurizr README](https://github.com/structurizr/structurizr), [commands](https://docs.structurizr.com/commands)
  and the archived [structurizr/cli](https://github.com/structurizr/cli).
- [Archyl](https://www.archyl.com/), from its own pages only; nothing was tried.
- [ArchUnit](https://github.com/TNG/ArchUnit), [D2](https://github.com/d2lang/d2).

Found by searches of GitHub repositories for architecture drift checks. Other tools may exist.
