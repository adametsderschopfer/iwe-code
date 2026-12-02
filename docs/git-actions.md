# Git actions

Git actions operate on the repository that owns the selected branch. Selecting history references
alone never changes the checked-out branch. Use the branch toolbar or right-click a branch to
execute an action. Dialogs retain the original repository when other selections change.

Projects can contain repositories in immediate subdirectories. Their branch groups and history rows
identify the owning repository. **Fetch all remotes** visits every discovered repository. Each
repository receives its own completion notification. Other actions affect only the selected branch's
repository.

The update icon separates its incoming arrow from the branch line so both remain clear at toolbar
size. The branch toolbar places equally sized action buttons above the branch tree. It stays visible
while the tree scrolls. The scrollbar reaches the panel's right edge without covering branch names.

| Action            | Behavior                                                                                      |
| ----------------- | --------------------------------------------------------------------------------------------- |
| Fetch all remotes | Fetch every configured remote using Git's fetch-all behavior.                                 |
| Checkout          | Switch to a local branch, create a tracking branch, or detach at a tag.                       |
| New branch from…  | Create a named branch from the selected reference. Switching is optional.                     |
| Update selected   | Update the selected local branch from its upstream using fast-forward changes only.           |
| Push              | Push the selected local branch to the chosen remote and destination branch. Set its upstream. |
| Rename            | Rename the selected local branch without replacing an existing branch.                        |
| Delete            | Confirm deletion of the selected local or remote branch.                                      |

Updating an inactive branch keeps the current checkout unchanged. Updating a remote reference
fetches its remote. Updates reject branches checked out in another worktree. Diverged histories
require resolution outside QIWE Code. Checkout and current-branch updates require clean working
files. Creating a branch without switching can preserve existing working changes.

Creation and renaming validate branch names before changing references. Checkout does not overwrite
an existing local tracking branch or ignored local files. Push never forces updates or implicitly
includes annotated tags. Selected pushes and remote deletions disable configured repository
mirroring. Local deletion rejects the current branch and branches Git considers unmerged. Branches
open in another working copy receive a specific error. Switch that copy to another branch before
retrying deletion. Remote deletion identifies its remote effect in the confirmation dialog. Tags
have separate actions for pushing and deleting.

## Multiple branches

Hold Command on macOS or Ctrl on Windows and Linux while clicking branches to toggle their
selection. Clicking a folder with that modifier toggles all its nested branches, including hidden
branches. Repository and local or remote groups support the same selection. Tags do not participate.
The counter below the branch list shows the number of unique selected branches. Selection does not
change the history filter. An ordinary branch click clears selection and filters history as before.
Other workspace clicks, Escape, project changes, and focus loss clear selection.

Right-click a selected branch or folder to show only **Push selected branches**, **Delete selected
branches**, and **Pull selected branches**. An action requires every selected branch to support it.
Push requires local branches and a configured remote. Delete excludes the current branch. Remove
that branch from selection before deleting the remaining branches.

Every batch opens a confirmation dialog with its branch list and repository names. Push offers a
remote selector for each repository and preserves branch names. Deletion describes remote effects
when remote branches are selected. Existing deletion safeguards still apply. Pull uses the same
update behavior as the individual branch action.

The batch executes sequentially in each branch's owning repository. One pending batch blocks other
Git writes. Completion reports success and failure counts. Failed branches remain in the dialog with
their individual errors. Confirm again to retry only those failed branches. Completed branches never
enter that retry. Project generations and request identifiers reject obsolete completions. No batch
operation starts without confirmation.

Pending actions disable further Git actions. Failures retain dialog inputs and never retry the
operation automatically. Refresh repository state before retrying an ambiguous failure. Subprocesses
use a 180-second deadline and bounded output. A timeout can occur after a remote accepts an action.

Completed operations show a notification with the affected branch or project. Failed operations show
a localized error notification and preserve any open dialog. Obsolete or duplicate responses never
produce new notifications.

Git uses existing repository configuration and SSH agents. Pipeline account sign-in does not
configure Git authentication. QIWE Code disables interactive terminal prompts.

On macOS, Git actions in QIWE Code disable configured credential helpers and password prompts. They
use system OpenSSH with Keychain access disabled. SSH keys and agents still work when they can
authenticate without prompting. An HTTPS remote that relies on a credential helper needs another
authentication method. These settings apply to Git actions launched by QIWE Code.

Automated tests use temporary repositories and local bare remotes. They cover branch operations,
dirty files, conflicting histories, linked worktrees, dialogs, and stale results. These tests never
push to a real provider or change the user's repositories.

## Branch and commit menus

Right-click a branch, tag, or commit to open its menu near the pointer. The menu keeps the selected
repository, reference, and commit. The commit menu opens after Git checks which actions are
available. Opening the menu leaves the history filter unchanged.

- Jump to a branch tip or a related commit. Choose a commit when several parents or children exist.
- Merge or rebase from a branch. For a remote branch, choose whether to fetch and merge or rebase.
- Push one tag or delete a local tag. Deleting a local tag leaves remote tags in place.
- Copy a commit hash, browse its snapshot, export its patch, or open its page on GitHub or GitLab.
  The snapshot opens for reading. Patch export requires a new file and excludes merge commits.
- Create a branch or tag from a commit. Enter a tag annotation to create an annotated tag.
- Switch to a commit, cherry-pick it, or revert it. Cherry-picking and reverting merge commits
  require you to choose the parent that defines the changes.
- Reset the current branch with Soft, Mixed, Hard, or Keep. Mixed is the default. Hard requires the
  current branch name. The reset dialog explains how each mode handles changes.
- Undo the latest local commit while keeping its changes staged, or edit its message. These actions
  require an ordinary commit at the branch tip with no evidence of publication in local remote
  references or tags. When a remote exists, they also require an upstream.

The module checks the repository again before applying confirmed changes. When Git stops on a
conflict, resolve and stage the affected files before continuing, or cancel the Git operation. While
that operation is active, the module blocks other Git writes to the repository.
