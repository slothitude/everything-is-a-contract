# Everything Is a Contract (EIC) — Universal SystemOne

A contractual operating model for intelligence: everything has an identity, every
capability has a contract, every interaction is governed, every change has history.

## Documents

| File | Role |
|---|---|
| [spec.md](spec.md) | Canonical requirements and architecture (§1–§18). Never edited during implementation. |
| [plan.md](plan.md) | Development plan: 12 phases, deliverables, acceptance gates, risks. |
| [todo.md](todo.md) | Live task tracker with per-phase acceptance gates. |

## Layout

| Directory | Contents |
|---|---|
| `contracts/` | Contract schemas (`schema/`), instances (`instances/`), interpretation fixtures (`fixtures/`) |
| `engine/` | Rust deterministic contract engine (`eic-engine`) |
| `editor/` | Godot contract editor (Phase 4) |
| `training/` | Python training pipeline (Phases 7–11) |
| `ledger/` | Evidence ledger data (§14.2) |

## Verified toolchain (2026-12-20, Rog)

- Rust / cargo 1.97.1
- Python 3.13.12
- Godot 4.7.1 installed (spec names 4.8 — decision pending before Phase 4)
- Training GPU: Lappy RTX 3060 Laptop 6GB, shared, queue-only (gpu-manager :8489)

## Build

```sh
cd engine
cargo build
cargo test
```
