# Audits

Point-in-time sweeps for bugs, dead code, and inconsistency. Also assessment and verification runs. Every file here is a historical record: frozen once it lands, dated by when it was
written, never rewritten. Current behavior lives in [`../reference/`](../reference/README.md).

## In progress

| Date | Document | Status |
|---|---|---|
| 2026-12-23 | [2026-12-23-code-audit.md](2026-12-23-code-audit.md) | Open — B37–B48 |

## Landed

| Date | Document | Status |
|---|---|---|
| 2026-12-19 | [2026-12-19-code-audit.md](2026-12-19-code-audit.md) | Done — B22–B32 fixed |
| 2026-09-24 | [2026-09-24-code-audit.md](2026-09-24-code-audit.md) | Resolved (2026-09-24) |
| 2026-09-24 | [2026-09-24-documentation-audit.md](2026-09-24-documentation-audit.md) | Resolved (2026-09-24) |

The 2026-09-24 code audit's library probes (P1–P11) are committed in
[`2026-09-24-code-audit/probe.rs`](2026-09-24-code-audit/probe.rs); its real-binary repros (R1–R7) stayed in scratch and are restated in the record.
The 2026-12-19 code audit's real-binary repros (R1–R6) are committed in
[`2026-12-19-code-audit/repro.sh`](2026-12-19-code-audit/repro.sh).
The 2026-12-23 code audit's real-binary repros are committed in
[`2026-12-23-code-audit/probe.py`](2026-12-23-code-audit/probe.py).
