# Development workflow

Follow these rules when [AGENTS.md](../../AGENTS.md) directs you here.

## AI Coding Agent Workflow

Before implementing a change:

1. Inspect the relevant existing code.
2. Understand the current architecture and established conventions.
3. Identify the responsible feature and architectural layer.
4. Reuse existing components and abstractions where appropriate.
5. For significant changes, briefly describe the implementation plan.
6. Implement the smallest complete solution.
7. Add or update meaningful tests.
8. Update the affected project documentation as part of the implementation.
9. Run relevant quality checks, including documentation formatting and applicable documented
   commands.
10. Review code and documentation for consistency, unnecessary complexity, and architectural
    violations.

Additional rules:

- Do not rewrite working architecture without a clear reason.
- Do not introduce unnecessary design patterns.
- Do not add abstractions purely for future possibilities.
- Do not create new dependencies without evaluating existing solutions.
- Avoid unrelated refactoring.
- Prefer targeted, maintainable changes.
- Preserve compatibility with existing project conventions.
- When an architectural rule must be broken, explain the trade-off before proceeding.
- Never invent library APIs or claim unsupported functionality exists.
- Prefer official documentation and examples matching installed dependency versions.

## Local build storage

- Check free disk space before running local build or test commands.
- Measure the Cargo output directory after builds and tests. Check custom output directories too.
- Clean unused build outputs when they exceed 50 GiB in total or the disk has less than 30 GiB free.
  Measure again after cleanup.
- Run `cargo clean --profile dev` from the repository root to remove local development builds. For a
  custom output directory, pass its path with `--target-dir`. Wait for active builds and tests to
  finish before cleaning their output directories.
- Remove temporary preview builds and platform-check outputs when the task ends. Store packages and
  review files that you need to keep outside build output directories.

## Commits and versions

Follow [release-note rules](release-notes.md) for every commit or version request. Collect
source-backed change items during commit preparation and include them with the implementation.
Prepare the version's authored release notes before creating its release tags.
