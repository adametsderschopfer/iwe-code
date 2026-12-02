# Package store and language support

## Context

QIWE already installs signed modules and imports JSON themes. Its editor starts local language
servers on demand. Frameworks need file associations, project detection and language server settings
that can change between application releases.

## Decision

Publish one versioned JSON catalog through GitHub Pages. Authors host release assets in their own
repositories. A record describes a module, theme or language package. It pins the source repository,
release asset, digest and version. The catalog declares platform compatibility, the minimum
application version and exact package dependencies. Maintainers review catalog changes. The
publication workflow downloads each release asset and checks its digest.

Use the application data directory for installed packages. Keep the last validated catalog for
offline browsing. Download and validate each update before switching the active version. Preserve
the previous working installation after a failure. Use the module signing key for executable
packages. A digest identifies downloaded bytes. The signature authenticates the publisher. Preserve
the local module installer and theme importer. Themes contain data and use the existing theme
validator.

Use a signed language archive for a language profile and optional platform executables. The profile
declares file associations, project markers, supported requests and server configuration. Select a
provider for each document within its owning subproject. Share an active session only within a
compatible project context. Keep editing commands, diagnostics, document synchronization and result
presentation in the application. Deliver framework-specific behavior through a profile or an
external adapter.

Keep existing server paths and locally installed tools usable during migration. Preserve the current
text workflows when a user opens an older workspace. Project preferences control activation
independently from the installation shared by the user's projects.

## Consequences

A package author can publish a compatible framework update independently of the editor. The package
maintainer tests each supported server version and documents external runtime requirements. An
installation can use its installed packages while the catalog is offline. A new download requires
access to the author's release asset. The maintainer must sign executable packages with the key
trusted by the installed application. Module processes and language servers run with the user's
operating-system permissions.

Bundling every server would couple tool updates to editor updates and increase the base
installation. A separate catalog service would add server operations. Git and release assets meet
the publication requirements.

See [external module trust and packaging](0002-external-modules.md) and
[editor behavior](../language-servers.md).
