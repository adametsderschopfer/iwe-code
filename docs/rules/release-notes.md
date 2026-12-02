# Release notes

Read this rule before preparing a commit, application version, release, or release-note change.

## Source of truth

Store authored notes in `docs/release-notes/releases.json` in the editor repository. The editor
embeds this file in the update window. The publication script renders the English GitHub release
body from the same items. The website reads the public ledger from the editor. See
[website synchronization](../website.md).

Keep each item factual, concise, and useful to application users. Maintain English, Russian, and
Spanish text together. Use `added`, `changed`, `fixed`, or `maintenance` for its category. Give each
item a stable, unique identifier. Record inspected commit identifiers or repository-relative source
paths in `sources`. Add a `platforms` list to items that apply to specific operating systems. Use
`macos`, `windows`, or `linux`. Omit the list for shared changes. The update window filters items by
the current operating system. Never infer completed features, publication dates, package
availability, or successful checks.

Historical paths refer to the editor repository at the corresponding version. Inspect an item at its
listed commit, the record's source commit, or its release tag. If a file moved or a change predates
the tagged snapshot, include its implementation commit among the item's sources. Source references
do not require Git history during compilation or publication.

## Every commit request

1. Inspect the exact changes authorized for that commit.
2. Create or update corresponding items in the `unreleased` record before committing.
3. Describe the resulting behavior while the implementation evidence remains available.
4. Include those items in the same commit as their implementation.
5. Preserve unrelated drafts outside that commit's scope.
6. Reuse existing items when they already describe the same change. Do not duplicate them.
7. Record factual maintenance work when a commit contains no visible behavior change.
8. Do not create an item for an empty or canceled commit request.

Release metadata commits can update their existing version record without duplicating its change
items. A commit request authorizes neither a version bump nor release publication by itself. Follow
the user's current restrictions on commits, tests, builds, pushes, and deployment.

An unreleased item has this shape:

```json
{
  "id": "clear-branch-selection-count",
  "category": "added",
  "text": {
    "en": "The branch list shows how many branches are selected.",
    "ru": "Список веток показывает количество выбранных веток.",
    "es": "La lista de ramas muestra cuántas ramas están seleccionadas."
  },
  "sources": ["src/ui/screens/git.rs"]
}
```

## Every version request

1. Read the accumulated unreleased items and compare them with the actual release scope.
2. Create a record whose version exactly matches Cargo.toml and the intended stable tag.
3. Move the included items into that record. Leave excluded work under `unreleased`.
4. Use `prepared` until publication succeeds. Keep unverified publication dates and tags absent.
5. Review all three translations.
6. Render the English release body with `--version VERSION --output FILE`.
7. Run `python3 .github/scripts/release-notes.py --check --version VERSION`.
8. Complete the authorized checks, version commit, package builds, and publication with its tag.
9. Verify the actual GitHub release before setting `released`, `publishedAt`, and its public tag.
10. Verify the version page after the website synchronizes the public release and editor ledger.

A version request includes preparation of its release notes. Do not postpone writing them until
after publication. Use one record and one public tag for each new version. Historical development
versions use `development` and do not claim published downloads. The unreleased record always uses
`prepared`, a null publication date, and an empty tag list. Keep already published notes intact
unless correcting a verified error.

## Verification and publication

Run `python3 .github/scripts/release-notes.py --check` after changing notes. This static validation
checks versions, item identifiers, categories, translations, and the format of source references.
Inspect the cited changes when authoring notes.

CI validates the ledger during planning. The intended version requires a matching prepared or
released record with items. A missing release note stops release jobs before builds begin. The
publication script supplies the authored English body with `gh release create --notes-file`. Each
body links to the version's page on the website.

Publish the release only after packages for all enabled targets are available. Follow
[the CI guide](../ci.md#publish-a-version).

The website repository owns its route tests and deployment. See
[website instructions](../website.md).
