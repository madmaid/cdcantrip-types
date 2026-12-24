# cdcantrip-types

The message types shared by the server and the drive agent of cdcantrip, a CD ripper. Both cdcantrip and cdcantripd depend on it. Keep its dependencies to about serde: no I/O, async runtime or framework.

## Specification

The specification lives in `.claude/rules/` of the cdcantrip repository and is shared by all three repositories. Read it before implementing or discussing changes.

* Entry points: `AGENTS.md` and `.claude/rules/implementation-plan/index.md` in cdcantrip
* How the work proceeds: `.claude/rules/implementation-plan/roadmap.md`
* Repository layout and versioning: `.claude/rules/implementation-plan/repositories.md`

Locally, the cdcantrip repository is expected at `../cdcantrip`.

## Language

Write everything in this repository in English: code, comments, documentation, CI files, commit messages and pull requests. The repository is public: do not write anything here that should stay private. Doc comments also appear in the OpenAPI schema of the server.

This applies only to what is written into the repository. Conversation with the user follows the user's own language settings.
