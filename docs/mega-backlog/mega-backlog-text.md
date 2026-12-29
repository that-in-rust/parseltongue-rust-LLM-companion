# Mega Backlog Text

Status: executable specification and writing workspace
Companion artifact: [mega-backlog-ascii](mega-backlog-ascii.md)

This document is the canonical textual workspace for the Parseltongue mega backlog. It turns historically grounded product ideas into short, source-linked backlog entries. The ASCII companion then turns the same material into terminal-readable diagrams.

## Executable Requirements

### REQ-MBT-001.0: Source-grounded backlog entries

**WHEN** a product idea is added to the backlog
**THEN** the entry SHALL include a short feature name
**AND** SHALL explain the user-visible capability in one or two sentences
**AND** SHALL include a commit-pinned source link to the historical Markdown evidence
**SHALL** omit entries that cannot be traced to a reviewed historical source

### REQ-MBT-002.0: Product outcomes over engineering chores

**WHEN** candidate source material describes work or a proposal
**THEN** the backlog SHALL retain capabilities, workflows, or improvements visible to a Parseltongue user
**AND** SHALL retain infrastructure or performance ideas only when the user benefit is explicit
**SHALL** exclude pure refactors, meeting logistics, and implementation details with no distinct product capability

### REQ-MBT-003.0: Duplicate merging without erasing alternatives

**WHEN** multiple sources describe the same capability
**THEN** the backlog SHALL merge repeated descriptions into one entry
**AND** SHALL keep the clearest historical source as the citation
**SHALL** preserve a separate entry when a revision describes a materially different user workflow or behavior

### REQ-MBT-004.0: Historical status preservation

**WHEN** a source states that an idea was shipped, rejected, superseded, or abandoned
**THEN** the entry SHALL preserve that statement as historical context
**AND** SHALL attribute the status to the historical source
**SHALL NOT** treat that historical status as a fresh audit of the current implementation

### REQ-MBT-005.0: Topic grouping

**WHEN** the backlog contains related entries
**THEN** the entries SHALL be grouped under plain topic headings that fit the material
**AND** SHALL make related user workflows easy to compare
**SHALL NOT** force entries into implementation-phase headings when a product topic is clearer

## Test Matrix

| req_id | test_id | type | assertion | target |
| --- | --- | --- | --- | --- |
| REQ-MBT-001.0 | TEST-MBT-DOC-001 | document lint | every entry has a name, user outcome, and commit-pinned source link | completeness |
| REQ-MBT-002.0 | TEST-MBT-DOC-002 | source review | sample entries describe user-visible outcomes rather than chores | product relevance |
| REQ-MBT-003.0 | TEST-MBT-DOC-003 | duplication review | duplicate source descriptions are merged without losing distinct workflows | deduplication |
| REQ-MBT-004.0 | TEST-MBT-DOC-004 | source comparison | explicit shipped/rejected/superseded claims are preserved as historical claims | status fidelity |
| REQ-MBT-005.0 | TEST-MBT-DOC-005 | structure lint | every entry appears under exactly one plain topic heading | organization |

## TDD Plan

1. STUB
- Create empty topic headings only after the source review reveals real topics.
- Create one backlog-entry template and one validation checklist.

2. RED
- Validate an intentionally incomplete sample entry.
- Confirm the validator or review checklist reports missing source, missing user outcome, or missing topic.

3. GREEN
- Write entries in the required format.
- Validate that each entry has a source link, topic, user outcome, and optional historical status.

4. REFACTOR
- Merge duplicate entries.
- Tighten wording to one or two sentences.
- Reorder topics for a product reader.

5. VERIFY
- Run the document lint and sampled source comparisons.
- Confirm every requirement ID above has at least one completed check.
- Confirm no idea was invented to fill a gap in the source material.

## Quality Gates

- [ ] Every entry has a stable source link pinned to a commit.
- [ ] Every entry states a user-visible capability and benefit.
- [ ] Entries with explicit historical status preserve that status as a historical claim.
- [ ] Duplicate ideas are merged without erasing meaningfully different alternatives.
- [ ] Pure implementation chores are absent.
- [ ] No entry lacks a reviewed historical source.
- [ ] The ASCII companion is updated after the text backlog changes.

## Open Questions

- Should entries carry priority, effort, or confidence fields after the first broad catalog exists?
- Should shipped/rejected/superseded ideas be visually separated or kept inline with status notes?
- Should the final mega backlog derive directly from `PRODUCT_FEATURE_IDEAS.md`, or should both cite the underlying historical blobs independently?

## Backlog Entry Template

```markdown
### [Short feature name]
[What the user could do and why it would help.]
Source: [document title or historical path](commit-pinned GitHub link)
Historical status: [only when the source explicitly states one]
```

## Backlog Entries

No entries yet. Entries will be added only after the historical Markdown versions are reviewed.
