# Rowray — build specs for Claude Code

> A fast, light CSV viewer and comparer for QA work. Windows and macOS. Files up to 1 GB.

## What's here
| File | Purpose |
|---|---|
| `../../CLAUDE.md` | Permanent rules for Claude Code |
| `../PROGRESS.md` | Build tracker, kept up to date by Claude Code |
| `../DECISIONS.md` | Decisions made while building |
| `../PERF.md` | Measured performance |
| `overview.md` | What we build, features, targets, rules for numbers |
| `architecture.md` | Workspace, parsing, index, compare design |
| `testing-strategy.md` | How each layer is tested, release checklist |
| `steps/` | Build steps, in order |

## Build order
Editing (20–22) is built before V2 (16–18), at Martin's request (DECISIONS 035).

| # | Step | Phase |
|---|---|---|
| 01 | Project setup & CI | V1 |
| 02 | Test data generator | V1 |
| 03 | File loading, encoding & delimiter detection | V1 |
| 04 | CSV parser & row index | V1 |
| 05 | App shell | V1 |
| 06 | Grid view | V1 |
| 07 | Selection & status bar totals | V1 |
| 08 | Search | V1 |
| 09 | Sort & filter | V1 |
| 09b | Split Desk redesign | V1 |
| 10 | Copy & export | V1 |
| 11 | Compare engine | V1 |
| 12 | Compare view | V1 |
| 13 | Compare reports & saved profiles | V1 |
| 14 | QA checks & column profile | V1 |
| 15 | Hardening & release v1.0.0 | V1 |
| 15b | Native Calm layout | V1+ |
| 15c | Search in all open files | V1+ |
| 20 | Cell editing, undo & save | Edit |
| 21 | Rows, paste & find and replace | Edit |
| 22 | Columns, review changes & crash recovery | Edit |
| 16 | Validation rules | V2 |
| 17 | Group by with totals | V2 |
| 18 | Masking in exported reports | V2 |
| 19 | Command line (optional, lowest priority) | Last |

## Setup
1. Install Rust (rustup), Git, and Xcode Command Line Tools (macOS).
2. Open the `rowray` folder in VS Code with Claude Code (or run `claude` there).
3. GitHub repos are created in step 01, only after your OK.

## Prompt for each step
```
Read CLAUDE.md, docs/PROGRESS.md, docs/specs/overview.md and docs/specs/architecture.md,
then implement docs/specs/steps/NN-<name>.md. Plan first. Keep docs/PROGRESS.md updated.
Meet every acceptance criterion, run all quality gates, commit, and stop for my manual test.
```

## Prompt to resume
```
Read CLAUDE.md and docs/PROGRESS.md. Tell me in 3 lines where the build stands,
then continue the current step from its first unticked item.
```
