# Step 13 — Compare reports & saved profiles

**Phase:** V1 · **Depends on:** 12

## Goal
Attach results to a ticket and repeat a comparison in one click.

## Tasks
1. Export differences as CSV.
2. Self-contained HTML report: files, options, summary, differences (capped, with the total stated); all values HTML-escaped; no external resources.
3. Save, load, rename and delete profiles.
4. Warn when a profile's columns are missing.

## Acceptance criteria
- [ ] The report opens offline in a browser.
- [ ] Cell values containing HTML are shown as text.
- [ ] A saved profile reproduces the same result.

## Tests
Escaping tests; profile round-trip.

## Martin tests by hand
- [ ] Attach a report to a test Jira ticket.
- [ ] Re-run a saved profile on new files.
