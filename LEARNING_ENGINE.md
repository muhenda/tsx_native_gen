# Internet-assisted learning engine: design and acceptance criteria

The existing `record_learned_rules` routine uses heuristics to catalog unknown tags and classes. Those records are not proof that a translation works. The future learning engine must separate **observed tokens**, **candidate translations**, and **verified rules**.

## Required workflows

1. Detect an unsupported construct and capture its source location, framework/version hints and a minimal reproducible fixture.
2. Search authoritative documentation first (React, Next.js, Tailwind, MDN and Android/Jetpack Compose). AI may propose a mapping but cannot be the sole source of truth.
3. Produce a candidate translation in a sandboxed fixture, not directly in the user's production output.
4. Run parser tests, Kotlin compilation, behavior tests and (where visual fidelity matters) screenshot comparisons.
5. Promote a candidate to the verified rule store only when required checks pass. Record failed attempts separately.
6. Reuse verified rules offline. Revalidate rules when compiler/backend versions change.

## Proposed rule record

- stable rule ID and construct signature
- source framework and version range
- source construct and normalized AST/style IR
- target Kotlin/Compose pattern
- documentation URLs and retrieval date
- fixture source and expected behavior
- parser, Kotlin/Gradle and screenshot test results
- confidence/status: observed, candidate, verified, rejected
- compiler version and rule schema version

## Security and reliability

- Internet learning must be opt-in and have an offline-only mode.
- API credentials must come from environment variables or an OS credential store, never source code or project files.
- Treat fetched documentation and model responses as untrusted data; never execute downloaded code as part of learning.
- Compile candidates in an isolated temporary project with time/resource limits.
- Do not let an AI response directly modify compiler source or silently replace an existing verified rule.
- Keep provenance, allow manual review, and support rollback.
- Cache only verified rules for automatic production use. Candidate rules may be displayed for approval but must not be silently applied.

## Acceptance tests before calling this feature implemented

- Online mode can research an unknown construct and retain citations/provenance.
- Offline mode can reuse a previously verified rule with no network request.
- An invalid candidate fails compilation and is not promoted.
- A valid candidate passes parser, Kotlin compile and behavior fixtures before promotion.
- API key absence produces a clear offline/fallback message.
- Network errors, rate limits and malformed responses do not corrupt the local rule database.
- The user can inspect, approve, reject, export and delete learned rules.
