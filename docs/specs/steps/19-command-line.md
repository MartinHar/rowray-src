# Step 19 — Command line (optional)

**Phase:** Last — not a priority · **Depends on:** 15

## Goal
Run comparisons and checks in CI. **Start only when Martin asks.**

## Tasks
1. `rowray-cli compare a.csv b.csv --profile p.json` and `rowray-cli check file.csv`.
2. Exit codes: 0 no differences, 1 differences or violations, 2 error.
3. Text and JSON output; HTML report option.
4. Example of calling it from a Playwright (TypeScript) download test.

## Acceptance criteria
- [ ] Same results as the app.
- [ ] Exit codes are covered by tests.

## Tests
CLI integration tests.

## Martin tests by hand
- [ ] Run it on two files and check the exit code.
