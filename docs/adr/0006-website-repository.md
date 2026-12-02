# Separate the website from the editor

## Context

The editor release workflow also published the website. A documentation change depended on the
editor's release infrastructure. Both builds used the same release notes.

## Decision

Keep the website source, its Git history, and its Pages deployment in
[qiwe-code-website](https://github.com/qiwe-code/qiwe-code-website). The editor owns its signed
downloads, its license, and its [release notes](../release-notes/releases.json). The website reads
the editor's public data during its build. Maintainers can refresh the website independently of
editor releases.

The [store repository](https://github.com/qiwe-code/qiwe-code-store) owns package listings and its
own Pages deployment. Package authors own their release assets. See the
[author guide](https://github.com/qiwe-code/qiwe-code-store/blob/main/docs/author-guide.md).

## Consequences

Website maintainers can ship and recover the site independently. Editor releases keep their signing
credentials in the editor repository. The website needs read access to public release data and
deployment access to its own Pages environment.

A scheduled refresh can leave a short delay between an editor release and its appearance on the
website. Maintainers can start a [manual refresh](../website.md#deliver-an-editor-release).
