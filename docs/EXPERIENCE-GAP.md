# HostCode experience gap — agent-first editors (original rebuild plan)

Research basis (official product/docs pages, 2026-12-24):
- https://antigravity.google/product/antigravity-ide/
- https://antigravity.google/docs/getting-started/

No code, assets, text, or branding copied. Only the *experience principles*
below are rebuilt in HostCode's own identity (native Rust, zero telemetry,
fail-closed, offline-model friendly, old/no-GPU machines).

## What a new user expects (and where HostCode stands)

| Expectation | HostCode today | Gap |
|---|---|---|
| One clear first screen: open folder / new task / recent work | Home + mode choice exists (v0.27.0) | Recent workspaces + starter tasks missing |
| Agent manager: spawn, watch, steer several agents | Agents panel + swarm view | Per-agent progress feed + approvals queue is thin |
| Reviewable artifacts instead of chat walls (plan, task list, diff, proof) | Proof cards in core, diff review module | **No unified artifact review model — this PR adds it (`mission`)** |
| Accept / reject / comment on agent edits inline | Staged diff review in core | GUI inline accept/reject + comment queue not wired |
| Tab autocomplete + jump-to-next-edit | LSP completion | Multi-line suggestion + next-edit jump missing |
| Browser verification with screenshot/recording proof | Research panel, browser gate in core | Screenshot proof attached to artifacts missing |
| Plugins / skills / rules / MCP, inspectable | Plugin registry + trust gates | GUI inspector + one-click enable missing |
| Permission presets (review / turbo) + sandbox | Approval gate policy in core | Named presets in GUI settings missing |
| Knowledge: rules + learned notes per workspace | Session memory notes | Workspace rules file auto-loaded into agent missing |
| One-click install, auto-update, signed builds | MSI/deb/dmg installers, unsigned | Signing + in-app update check missing |
| Import setup from other editors | — | Importer for rules/skills/MCP missing |

## Bounded rounds (one at a time, merge on owner yes)

1. **This PR:** mission artifact review model in `host-core` (task list,
   plan, changes, proof, walkthrough; accept/reject/comment; bounded;
   secret-refusing) + this gap list.
2. GUI: artifacts tab in Overview panel wired to the model.
3. GUI: inline diff accept/reject + comment queue.
4. Home: recent workspaces + starter task prompts.
5. Permission presets in Settings (Review / Balanced / Turbo), fail-closed.
6. Workspace rules file (`.hostcode/rules.md`) loaded into agent context.
7. Screenshot proof attachment via browser research panel.
8. Signed builds + update check.
