# Website

The public website lives at [qiwe-code.ru](https://qiwe-code.ru/). Develop and publish it from the
[website repository](https://github.com/qiwe-code/qiwe-code-website). Its README covers local
development, content, checks, and deployment.

## Deliver an editor release

1. Prepare the editor's [release notes](release-notes/releases.json).
2. Publish the signed application through the [editor release workflow](ci.md#publish-a-version).
3. The website reads stable releases and their installer links from GitHub. It reads the authored
   notes from the editor repository. The website checks for updated data every hour.
4. For an immediate refresh, run **Website** on `main` in the
   [website repository](https://github.com/qiwe-code/qiwe-code-website/actions/workflows/website.yml).
   Check the published download links and the version page at `/docs/release-notes/VERSION/`.

## Deliver a website change

Open a pull request in the website repository. Review its formatting, lint, type, dependency,
generation, and browser checks. Merging into `main` starts the website build and publishes the
verified output to GitHub Pages. A failed build leaves the previous deployment available.

## Deliver a store package

Publish the versioned asset in the author's repository. Submit its catalog entry to the store. The
store workflow publishes accepted entries for QIWE. The
[author guide](https://github.com/qiwe-code/qiwe-code-store/blob/main/docs/author-guide.md) covers
modules, themes, and language support. A
[Russian edition](https://github.com/qiwe-code/qiwe-code-store/blob/main/docs/author-guide.ru.md)
covers the same steps.

See the [repository decision](adr/0006-website-repository.md) for ownership and recovery.
