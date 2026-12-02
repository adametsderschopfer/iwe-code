# Package store

Open **Settings → Package store**. Search by title, description, package ID or author. Choose a
category to browse modules, themes or language support. Select **Installed** to see packages you
already have. Select the arrow beside a package to see its author, license and dependencies.

## Publish your package

Build a module, export a theme, or package a language profile. Publish its versioned asset in a
GitHub Release. Submit the asset URL and SHA-256 digest in a catalog pull request. The store checks
and publishes the entry after review. QIWE then lists the package in Settings.

The [author guide](https://github.com/qiwe-code/qiwe-code-store/blob/main/docs/author-guide.md)
covers signing, asset formats, validation commands, updates, and installation checks. Read the
[Russian edition](https://github.com/qiwe-code/qiwe-code-store/blob/main/docs/author-guide.ru.md)
for the same instructions in Russian.

## Install and manage packages

Select **Install** to download a package from its author's release. For an executable package,
review the package list and confirm installation. A module also lists the permissions it requests.
Module processes run with your account's operating-system permissions.

QIWE resolves required language packages and downloads their exact versions together. A project can
use shared dependencies across several frameworks. QIWE includes compatible updates for installed
language packages that depend on an updated package. The app commits the group after all downloads
and validations succeed.

Select **Update** when the catalog contains a newer compatible release. Expand a package to manage
it. Use **Disable** to stop using an installed package. **Enable** makes it available again. A
language package also offers a switch for your selected project. Disabling a language dependency
also disables its dependents in that project. Remove dependent packages first when removing their
shared dependency.

Installing a theme applies it. Select another installed theme in **Settings → General**. Users can
still [import a theme](themes.md) or [install a local module](modules.md#external-modules).

QIWE caches the last valid catalog. When the connection fails, you can browse that catalog and use
installed packages. Select **Retry** to refresh the catalog. Select **Install** or **Update** again
to retry a package download.

## Files and verification

The store reads a versioned catalog from GitHub Pages. Each record identifies a GitHub repository,
an exact release asset, a SHA-256 digest and compatible platforms. QIWE checks the downloaded bytes
before using the asset. Theme validation checks the ID and contents. Executable packages also
require an Ed25519 signature from QIWE. Version 1.6.8 verifies signatures from the current and
previous package signing keys. Authors signing a package with the current key set its minimum
application version to 1.6.8 or later.

The store keeps its catalog and installation registry under `store/` beside `workspace.json`. It
stages store themes and language packs in version-specific directories under `store/packages/<id>/`.
One registry replacement activates the staged versions. Existing and store-installed modules share
the [external module registry](modules.md#external-modules). Manual theme imports use the existing
themes directory.

A language archive contains `manifest.json`, its binary `manifest.sig`, and `assets/language.json`.
The signed manifest binds the package ID, version, minimum app version, and digest of each payload
file. An optional platform executable lives under `binaries/<target>/`. The manifest names the
executable for each supported target. The installed language profile defines file associations,
project detection, and language server configuration. See the
[architecture decision](adr/0005-package-store.md) and [code assistance guide](language-servers.md).

## Package names and compatibility

The editor opens both `.qiwe-module` and `.iwe-module` files. Language packages support
`.qiwe-language` and `.iwe-language`. The public v1 catalog keeps `.iwe-module` and `.iwe-language`
release URLs so older editors can read the complete catalog. Existing signatures, package IDs, and
dependency versions still identify the same packages.
