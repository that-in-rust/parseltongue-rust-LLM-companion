# Mega Backlog ASCII

Status: executable specification and ASCII workspace
Companion artifact: [mega-backlog-text](mega-backlog-text.md)

This document is the terminal-readable visual companion to the
textual mega backlog. It does not replace the text backlog. It
compresses source-grounded ideas into ASCII panels, flows,
and topic maps.

## Executable Requirements

### REQ-MBA-001.0: ASCII-only diagrams

**WHEN** an ASCII representation is added
**THEN** every diagram character SHALL be plain ASCII
**AND** SHALL avoid Unicode boxes, emoji, and decorative symbols
**SHALL** remain readable in a raw text file or terminal

### REQ-MBA-002.0: Terminal width discipline

**WHEN** an ASCII page or panel is added
**THEN** diagram lines SHOULD fit within 84 columns
**AND** SHALL prefer vertical sections over horizontal sprawl
**SHALL** use repeated panel widths and consistent gutters

### REQ-MBA-003.0: Text backlog traceability

**WHEN** the ASCII companion represents backlog ideas
**THEN** each topic SHALL correspond to a text-backlog topic
**AND** each panel SHALL use the same short feature name
**SHALL NOT** introduce an idea absent from the text backlog

### REQ-MBA-004.0: Layout selection

**WHEN** a backlog section is represented
**THEN** the layout SHALL use one fitting diagram pattern
**AND** SHALL use one dominant visual move per section
**SHALL NOT** mix topology, sequence, glossary, and tradeoffs

### REQ-MBA-005.0: Change synchronization

**WHEN** text backlog names, topics, or groups change
**THEN** the ASCII companion SHALL update in the same edit
**AND** SHALL preserve alignment with the text backlog
**SHALL** mark outdated panels for replacement

## Test Matrix

| req_id | test_id | type | assertion | target |
| --- | --- | --- | --- | --- |
| REQ-MBA-001.0 | TEST-MBA-LINT-001 | lint | ASCII only | portability |
| REQ-MBA-002.0 | TEST-MBA-LINT-002 | lint | width budget | readability |
| REQ-MBA-003.0 | TEST-MBA-DOC-001 | cross-doc | names match | traceability |
| REQ-MBA-004.0 | TEST-MBA-REV-001 | review | fitting layout | clarity |
| REQ-MBA-005.0 | TEST-MBA-DOC-002 | cross-doc | panels updated | consistency |

## TDD Plan

1. STUB
- Define width budget, section order, and panel template first.
- Use the ASCII layout quality checker as the initial validator.

2. RED
- Test a sample panel containing a Unicode box character.
- Confirm the character or width check rejects it.

3. GREEN
- Draw panels with ASCII-only characters and short labels.
- Keep prose outside boxes and use vertical sections.

4. REFACTOR
- Align repeated cards to one grid.
- Split dense figures into smaller sections.
- Remove decoration that does not help comprehension.

5. VERIFY
- Run the ASCII quality checker on this file.
- Compare topic and feature names against the text backlog.
- Confirm every requirement above has one completed check.

## Quality Gates

- [ ] Diagram blocks contain ASCII only.
- [ ] Diagram lines fit the width budget.
- [ ] Panels use short labels rather than paragraphs.
- [ ] Repeated cards share widths and gutters.
- [ ] Every represented feature exists in the text backlog.
- [ ] Every ASCII topic names its text-backlog topic.
- [ ] Dense figures are split before horizontal panning.

## Open Questions

- Should the final artifact be one long page or several pages?
- Should priority or status be visual, or remain neutral?
- Should the checker become a repo script as the backlog grows?

## Production Flow

```text
+----------------+     +----------------+     +----------------+
| Historical     |     | Text backlog   |     | ASCII backlog  |
| Markdown blobs | --> | grouped ideas  | --> | aligned panels |
+----------------+     +----------------+     +----------------+
         |                    |                     |
         |                    v                     v
         |             user outcomes          terminal map
         |             source links           topic rhythm
         v
  no invented ideas
```

## Topic Panel Template

```text
Topic: <topic name>

+-------------------+  +-------------------+  +-------------------+
| feature name      |  | feature name      |  | feature name      |
| user outcome      |  | user outcome      |  | user outcome      |
| source grounded   |  | source grounded   |  | source grounded   |
+-------------------+  +-------------------+  +-------------------+
```

## ASCII Backlog Map

No backlog panels yet. Panels will be added only after entries
exist in [mega-backlog-text](mega-backlog-text.md).
