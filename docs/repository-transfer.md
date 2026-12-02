# Repository transfer and recovery

The source repository is `adametsderschopfer/iwe-code`. The destination is `iwe-code/iwe-code`. The
stable GitHub repository ID is `1450467678`. At transfer time, the editor repository hosted
`iwe-code.ru`. The [website repository](https://github.com/iwe-code/iwe-code-website) now owns the
domain and deploys the website.

## Before transfer

Check the authenticated account's administrator access on the source and owner role in the
destination organization. Confirm that the destination repository name is available. Record branch
and tag references, releases, issues and pull requests. Record the current Pages configuration,
domain, workflows, environments, variables, hook names and secret names. Keep signing key material
in its original protected storage.

The initial check found one branch, 65 tags and 54 releases. The latest stable release was `v1.6.7`
with 20 assets. The remote main revision was `a93747a1e22a8f22fd7c28d8d57ac083743cc169`. GitHub
reported no protection on main and no rulesets. GitHub Actions used the workflow source for Pages.
The Pages environment allowed main deployments. The repository had no webhooks or deploy keys.
Release signing and module signing use separate keys.

## Transfer and verify

Use GitHub's repository transfer operation. Verify the repository ID, owner, refs and existing
release assets after transfer. Check both the original and destination repository addresses with
unauthenticated requests. Update local remotes and the source references used by the application,
website and installers. Preserve the redirect from the previous repository name. Reusing that name
can remove the redirect.

Verify the custom domain, HTTPS response and actual download links. Reapply the Pages workflow
source and custom domain if GitHub clears them. Retain the original DNS records while GitHub serves
the same custom domain. Run the website workflow and verify the deployment URL.

Test the release listing through the URL embedded in the previous client. Verify the manifest
signature with the original public key. Download and verify each declared platform archive. Exercise
an earlier released client in an isolated workspace when testing updates. Verify all enabled
workflows, permissions, environment protections and signing settings.

## Transfer verification

GitHub kept the original repository ID. The branch, tag and release inventories matched after
transfer. The release comparison included all asset IDs, names, sizes and GitHub digests. GitHub
retained the Actions workflows, repository secrets, repository variables, environments, branch
settings and Pages configuration. The custom domain returned the website over HTTPS. The previous
API endpoint and asset links served all six signed update archives with their original hashes. An
isolated macOS copy of version 1.6.6 downloaded and installed 1.6.7 after the transfer. The
installer restarted the updated application. macOS verified its bundle signature.

GitHub did not transfer the personal account's GitHub App installations. The source listed two
Dokploy installations, Qwen Coding Agent, Timeweb Cloud Apps and Vercel. GitHub Pages and the
repository workflows operate independently of these installations.

## Recovery

Restore Pages settings in the website repository and redeploy a known-good revision if the site
fails. See [website delivery](website.md). If GitHub reports a domain ownership conflict, verify the
domain with the destination organization using its supplied DNS record. Preserve the previous
release tags and assets throughout recovery. Inspect GitHub redirects if older clients lose access.
An affected published client uses its embedded endpoint until it receives an update. Escalate a
missing repository redirect to GitHub before reusing the previous namespace.

[GitHub repository transfer behavior](https://docs.github.com/en/repositories/creating-and-managing-repositories/transferring-a-repository)
