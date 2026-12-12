# Maintainable Kubrick modules

## Problem

Seven modules independently interpret the character table. Gates and prompts
import shot orchestration to read join fields. Equivalent scalar policies
have drifted into separate private helpers.

## Proposed outcome

The owner's December 11 governance request directs incremental local
refactoring. Give each identical rule one implementation, migrate callers,
test boundary behavior and prevent new cycles. Record decisions and remaining work.

## Affected users and systems

Filmmakers, agent contributors, CLI and MCP callers, Hermes packaging and CI.

## Constraints and non-goals

Preserve public imports, proposals, evidence semantics, legacy inputs and
output formats. Regenerate the mirror. No contract rewrite, corpus changes,
publishing, promotion, spend or deployment.

## Open questions

Defer changes to defaults, evidence interpretation and public API removals
to the owner. They do not block equivalent internal migrations.

## Verified and assumed claims

| Claim | Label | Basis |
|---|---|---|
| Seven matching character selectors | OBSERVED | Python AST comparison at a6d2a5f |
| Fewer edit sites reduce future drift | INFERRED | Identical rules now change together |

## Author and date

Codex, 2026-12-11, implementing the user-supplied intent.
