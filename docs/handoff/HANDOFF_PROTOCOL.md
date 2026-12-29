# OxideCode Agent & Session Handoff Protocol

> Defines the mandatory structure for transferring work cleanly between AI agent sessions, specialized `agents.d/` roles, and human engineers without context loss or duplicated effort.

## When a Handoff Packet Is Required
1. **End of any agent work session** where tasks remain open or unverified.
2. **Role transfer** between two `agents.d/` agents (e.g., `Agent 04` finishes an `.rvx` schema update and hands off runtime loading to `Agent 05`).
3. **Phase transition** (e.g., Phase 0 -> Phase 1).
4. **Blocker escalation** (missing toolchain, upstream API breaking change, failing golden extension test).

## Required Files to Update
1. Update the live root summary in [`HANDOFF.md`](file:///d:/Other%20Proj/rust-vscode/HANDOFF.md).
2. Create an immutable numbered snapshot in `docs/handoff/NNNN-<short-slug>.md` for phase milestones or cross-agent transfers.
3. Update task statuses in [`TASKS.md`](file:///d:/Other%20Proj/rust-vscode/TASKS.md).

## Standard Handoff Packet Schema

Every snapshot in `docs/handoff/` MUST include the following sections:

```markdown
# Handoff NNNN — <Title>
- Date: YYYY-MM-DD
- From Agent: <agents.d/XX-...>
- To Agent: <agents.d/YY-...>
- Phase / Task IDs: <TXXX..TYYY>

## 1. Completed & Verified Artifacts
(Exact file paths + summary of changes)

## 2. Verification Log (Never Fabricated)
- Commands run + exact pass/fail outcome
- Commands NOT run + exact reason

## 3. Architectural / Contract Changes
(Links to new/updated ADRs or spec files)

## 4. Known Blockers & Open Risks
(Concrete blockers with exact remediation steps)

## 5. Exact Next Actions (Ordered)
(Numbered task IDs with exact target files and exit criteria)
```
