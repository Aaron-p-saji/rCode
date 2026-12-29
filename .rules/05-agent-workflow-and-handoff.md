# Rule 05 — Agent Workflow & Handoff Protocol

## 1. Before Starting Any Task
1. Read [AGENTS.md](file:///d:/Other%20Proj/rust-vscode/AGENTS.md) and your role file under `agents.d/`.
2. Read [HANDOFF.md](file:///d:/Other%20Proj/rust-vscode/HANDOFF.md) to inherit active context, known blockers, and in-flight work.
3. Claim a specific Task ID from [TASKS.md](file:///d:/Other%20Proj/rust-vscode/TASKS.md) before modifying code.
4. Check relevant ADRs in `docs/adr/` so your implementation honors existing architectural decisions.

## 2. During Execution
- Stay strictly within the crate ownership boundaries declared in your `agents.d/` role spec unless coordinated through the Orchestrator (`agents.d/00-orchestrator.md`).
- If a cross-crate contract (`oxide-rpc`, `oxide-base`, `.rvx` schema) must change, update the specification doc AND add/amend an ADR first.
- Write unit tests for every public API and golden parity tests for every VS Code semantic rule you implement.

## 3. Git Multi-Branch & Merge Workflow (Mandatory)
- **Never commit directly on a single monolithic branch** across multiple tasks or phases.
- **Branch Hierarchy**:
  - `master`: Clean, merged, phase-gated baseline.
  - `phase-<N>/<phase-slug>`: Phase integration branch cut from `master`.
  - `phase-<N>/<TASK_ID>-<short-slug>`: Atomic task branch cut from the active phase branch.
- **Full Commit Messages**: Every commit MUST include a structured conventional header (`feat(crate): ...`, `docs(adr): ...`, `refactor(crate): ...`) plus a multi-line body summarizing architectural motivation, key changes, affected crates/ADRs, and verification status.
- **Explicit Merge Commits**: Merge every completed task branch back into its phase branch using `git merge --no-ff`, and merge each completed phase branch into `master` using `git merge --no-ff` so the full multi-branch history is preserved.
- **Phase Gate**: Push completed phase branches and `master` to `origin`, update `HANDOFF.md` & `TASKS.md`, and pause for human verification and approval before beginning the next phase.

## 4. Before Finishing / Handing Off
1. Run `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` (if Rust toolchain is present; if absent, document the exact unexecuted verification commands explicitly — never fabricate pass results).
2. Update task status in [TASKS.md](file:///d:/Other%20Proj/rust-vscode/TASKS.md).
3. Update [HANDOFF.md](file:///d:/Other%20Proj/rust-vscode/HANDOFF.md) and append a dated snapshot in `docs/handoff/` if completing a phase or switching agent roles.
4. Leave the workspace clean: no untracked scratch files, no commented-out dead code, no hardcoded local machine paths in code.
