# Architecture

The application provides named spaces, projects, source previews, Git history, pipelines, and
settings. Bundled modules add optional capabilities through a typed catalog and application-owned
runtimes.

`modules/deployment/` owns remote browsing, connection forms, profile forms, and transfer
coordination. The transfer engine and protocol adapters live in `infrastructure/deployment/` because
the command line shares them. `domain/deployment/` defines connection metadata, profiles,
exclusions, and reversible path mappings without external access. Workspace metadata stores shared
connections and keys. Each space stores its deployment profiles. Older configurations receive empty
deployment collections through Serde defaults.

`app/modules/deployment.rs` connects module events to persistence, notifications, settings, and
source tabs. The right deployment panel uses the shared resize widget with reversed drag direction.
Remote source tabs retain immutable text snapshots and reuse the existing comparison renderer. The
module exposes typed events and results without importing application state. `ui/activity.rs`
positions background-operation details above the shared bottom-right status bar. Deployment owns
operation state and supplies controls through its public view boundary. Comparison request effects
open pending source tabs before network work completes. Local preview preparation runs
independently. Request generations reject stale preparation results. Completion updates the existing
comparison without reopening closed tabs or changing the selected tab.

Deployment adapters use ssh2 for SFTP and SuppaFTP with Rustls for FTP/FTPS. Each queued operation
owns a blocking worker, bounded copy buffers, cancellation token, and request identifier. Secret
buffers zeroize on drop and redact debug output. Saved secrets use a separate operating-system
credential namespace. Views never perform network or filesystem operations. See
[deployment](deployment.md) for behavior, limits, and verification.

The settings window uses persistent left navigation and a separate scrollable section on the right.
Deployment uses separate secondary windows for shared connections and servers. The interface labels
stored deployment profiles as servers without changing their data format. Each editor uses a server
list, aligned fields, independent scrolling, and a persistent save footer. The server editor lists
profiles across spaces. Saving a project change moves the profile between space records. Profile
tabs separate connection settings, mappings, and exclusions. The SFTP key selector opens the shared
key manager. Module-owned dialogs name new items, select server folders, edit SSH key references,
and confirm discarded drafts. The host supplies the shared modal overlay and explicit Escape
dismissal messages. The operation target chooser uses an editor-local context popup with keyboard
selection. The key dialog preserves its parent connection draft and rejects obsolete file-picker
responses. The settings window extends into the macOS titlebar, with an opaque header below native
window controls.

`app/repository_cache/` keeps the last successful initial Git snapshot for eight recent project
directories. Snapshots include repository identities, history cursors, the selected branch, and
expanded branch groups. Project switches restore cached data before starting generation-checked
repository reads. Temporary errors preserve cached content. Confirmed missing repositories
invalidate their entries.

`main` checks internal update flags before running command-line commands such as `workspace list`.
The graphics launcher starts a separate process for each graphics attempt. That process forwards
external requests to a running instance or accepts them before opening a window. See
[the command line](cli.md) for commands, output formats, and exit codes.

The `--mcp` flag starts the Model Context Protocol server before all gates. The transport in
`infrastructure/mcp/` exchanges JSON-RPC messages over standard input and output, one per line.
`app/mcp/` routes tool calls to workspace metadata, bounded file reads and writes, the fuzzy search
walk, read-only Git commands, CI reads, and deployment reads. The MCP window tool queries the live
window through the local endpoint. The event loop returns a bounded projection without changing
application state. CI tools reuse repository discovery, provider adapters, and saved credentials.
File writes reuse the editor's conflict-checked save with a revision token from the latest read. See
[the MCP server](mcp.md) for tools and limits.

| Module                                                | Responsibility                                                                           |
| ----------------------------------------------------- | ---------------------------------------------------------------------------------------- |
| `main.rs`                                             | Route headless commands and connect the graphics launcher to the window process          |
| `cli/`                                                | Run headless workspace and deployment commands                                           |
| `infrastructure/mcp/`                                 | Serve JSON-RPC transport lines and negotiate the MCP protocol                            |
| `app/mcp/`                                            | Serve workspace, files, window state, search, Git, CI, and deployment tools              |
| `app/`                                                | Configure the window, own interface state, and process native material results           |
| `app/notifications.rs`                                | Bound operation notifications, coalesce duplicates, and manage dismissal timers          |
| `app/project_changes/`                                | Refresh sidebar change indicators for inactive projects with bounded Git status reads    |
| `ui/notifications.rs`                                 | Overlay localized result cards without resizing the workspace                            |
| `domain/`                                             | Model spaces, projects, preferences, accounts, remotes, commits, and graph relationships |
| `modules/`                                            | Register bundled modules and contain their implementations                               |
| `modules/terminal/`                                   | Own terminal state, interface, input, styles, shell sessions, and unit tests             |
| `ui/screens/`                                         | Compose workspace, Git, pipeline, and settings screens                                   |
| `ui/code.rs`, `ui/code/`                              | Prepare highlighted source lines and preserve their text layout                          |
| `ui/icons.rs`, `ui/file_icons.rs`                     | Draw interface icons and compact file-type symbols                                       |
| `ui/graph.rs`                                         | Draw commit ancestry                                                                     |
| `ui/theme/`                                           | Define shared Iced controls, theme colors, typography, and the native material fallback  |
| `ui/modal/`                                           | Compose dialog panels, titles, actions, backdrops, and keyboard handling                 |
| `ui/tooltip.rs`                                       | Apply shared spacing and styling to hover hints                                          |
| `i18n/`                                               | Format embedded Fluent translations and recover from missing messages                    |
| `infrastructure/workspace.rs`                         | Save workspace metadata and read bounded local previews                                  |
| `infrastructure/project_index.rs`                     | Cache directory metadata and prioritize background folder reads                          |
| `infrastructure/file_operations/`                     | Validate and execute explicit local project file operations                              |
| `infrastructure/repository.rs`                        | Read Git history, branches, changed paths, and historical blobs                          |
| `infrastructure/repository/discovery.rs`              | Discover containing and direct child Git repositories                                    |
| `infrastructure/repository/project.rs`                | Merge bounded history streams from discovered repositories                               |
| `domain/repository/project.rs`, `app/repositories.rs` | Preserve repository identities across history and source navigation                      |
| `domain/git.rs`, `app/modules/git/git_actions/`       | Define Git operations and coordinate dialogs, pending actions, and results               |
| `modules/git/transport/`                              | Validate references and execute explicit Git operations                                  |
| `ui/context_menu/`                                    | Detect right-clicks and anchor menus inside the window                                   |
| `ui/resize/`                                          | Resize the file panel while preserving child widget state                                |
| `ui/changed_tree/`                                    | Display compact changed-file trees with counts and status colors                         |
| `modules/pipelines/transport/mod.rs`                  | Read GitHub Actions and GitLab pipeline APIs                                             |
| `domain/jobs.rs`                                      | Model stages, jobs, and provider-supported actions                                       |
| `app/modules/pipelines/jobs.rs`                       | Coordinate job selection, cached details, refresh, and pending actions                   |
| `app/modules/pipelines/jobs/overview.rs`              | Cache visible pipeline summaries and coordinate stage or job popups                      |
| `modules/pipelines/transport/jobs.rs`                 | Load paginated jobs and submit explicit provider actions                                 |
| `infrastructure/auth/`                                | Implement GitHub device authorization and GitLab PKCE callbacks                          |
| `infrastructure/auth.rs`                              | Validate accounts, refresh tokens, and serialize credential operations                   |
| `infrastructure/credentials.rs`                       | Store provider credentials and share session reads                                       |
| `infrastructure/http.rs`                              | Enforce HTTPS, response bounds, request deadlines, and redirect restrictions             |
| `infrastructure/process.rs`                           | Bound asynchronous subprocess time and output                                            |
| `infrastructure/graphics/`                            | Start graphics backends in platform priority order                                       |
| `infrastructure/window_effect/`                       | Configure native resizing and zoom on macOS                                              |

Composition connects the interface, localization, and infrastructure. Interface modules never import
infrastructure. Translation logic performs no operating-system access. Add application and domain
layers when concrete features require them. Current application orchestration remains in `app/`.

Filesystem work and highlighting run on blocking workers. Subprocesses use Tokio tasks with bounded
output and timeouts. Generation identifiers prevent stale results from replacing a newer selection.
Views do not access the operating system. Source contents are not indexed or stored in workspace
metadata. Explicit editor saves write source files. Saved metadata uses Serde and atomic
temporary-file replacement. Native directory selection uses `rfd`. Syntect highlights source with
bundled `two-face` grammars and the Gerry Darcula palette. `open` delegates approved links to the
system browser.

The local source reader opens each file once to prepare its initial view. It reuses the first buffer
when the byte or line limit requires paging. Oversized source reads use bounded pages through
`infrastructure/workspace/pages.rs`. Page boundaries preserve UTF-8 and CRLF, with limits of 512 KiB
and 4,096 newline characters. Local pages seek directly and compare file metadata before and after
reading. Changed snapshots restart at the first page. Git pages stream `cat-file` output, discard
the preceding bytes, and stop the child after reading the requested range. Git page reads retain the
25-second process deadline. Tabs retain cursor history, and request identifiers reject obsolete page
responses. Only the current page receives syntax preparation. Paged documents skip comparison and
automatic content polling. Syntax state restarts on each page, and lines over 16 KiB remain plain
text.

`ui/code/frozen_gutter/` pins line numbers and change markers to the horizontal viewport edge. It
clips scrolling source separately and redraws the gutter with its original row background. The
wrapper preserves vertical positioning and rejects source clicks beneath the gutter. Plain source
and both comparison views share this wrapper without changing scroll identifiers or cached row
layouts.

`ui/code/selection/` shares tab selection state across virtual source rows. Iced paragraph hit
testing maps pointer positions to UTF-8 boundaries. Syntax spans keep their colors while selected
ranges receive the current theme's selection background. Comparison columns use separate source
coordinates. Documents retain original lines alongside displayed spans so clipboard copies preserve
tabs and empty lines. Selection revisions invalidate visible row layouts. Document fingerprints
invalidate stale selections after refresh, and page requests use existing tab identifiers.

`app/line_navigation.rs` coordinates numbered-line navigation and its localized modal dialog. It
reveals folded targets through the existing folding projection and restores source scroll offsets.
Selection state marks the target row separately from its selected text. Source views highlight its
full width and line number, including empty target rows. Large-file searches reuse bounded page
reads with a 45-second overall deadline. Search identifiers, tab identifiers, and project
generations reject stale results after cancellation or navigation. The dialog defaults to Command+L
on macOS and Ctrl+G on Windows and Linux.

The shared process launcher resolves Git for repository reads and explicit Git operations. On
Windows, it prefers `git.exe` from `PATH`, then checks standard Git for Windows installation
directories. Custom installations still require `PATH` configuration. On macOS, explicit Git actions
override credential helpers, askpass, and SSH settings for the launched process. See
[Git actions](git-actions.md) for authentication behavior.

Notifications keep typed message keys and optional user context in application memory. They never
persist with workspace settings. Successful action responses enqueue notifications after request and
project checks. Error messages use existing localized mappings. Success and error notifications
start closing after five seconds. Each card has its own hover pause and remaining-time bar. Closing
retains each card for a 200-millisecond rightward slide and a 200-millisecond gap collapse. The
motion wrapper preserves measured card heights, stable keys, and bottom alignment while releasing
space. Active timers update every 33 milliseconds. Closing animations update every 16 milliseconds,
including while other cards remain paused. The timer stops when all remaining cards are paused.
Stable notification keys preserve each card's hover state when its neighbors change. The
notification stack captures clicks inside its cards and preserves workspace clicks outside them.
Modal dialogs keep their existing error messages.

Git status uses NUL-delimited records and preserves renamed paths. Application state aggregates file
status into folder decorations. Background polling refreshes status, affected directories, and the
open working file every three seconds. Separate request identifiers reject stale project and preview
results. When a tab needs no working-file refresh, the selected project reports only distinct status
snapshots after its first poll. The inactive-project scan collects status results before it updates
the workspace. One scan sends one result message, including when several projects finish close
together. Matching content fingerprints avoid repeated highlighting and preserve scroll position.
Preview refreshes reuse the status snapshot's canonical scope and repository roots. A single bounded
cache retains the previous source by repository, HEAD revision, and original path. Polling still
resolves HEAD, so branch switches invalidate cached baselines. Git commands disable optional index
writes. Source comparison reads bounded blobs and keeps all source contents in memory. The `similar`
crate compares source lines with a 300-millisecond algorithm budget on blocking workers. The viewer
retains unchanged lines and marks inserted, replaced, and removed lines without losing syntax
colors.

Comparisons retain aligned pairs that reference the unified document's highlighted lines. Each pair
keeps both original line numbers. Change blocks provide connector geometry without copying source
text. Word comparison uses a shared 150-millisecond deadline and skips lines over 8 KiB. Blocking
workers prepare these structures. Shared immutable lines avoid deep copies during preparation.
Sparse syntax checkpoints permit unchanged-block reuse only when complete parser states match.
Comparison assembly computes line changes once and shares the equal ranges with syntax preparation.
Identical snapshots reuse existing syntax directly. Prepared tab expansion removes per-frame text
copies during selection. The word-span builder advances through ordered change ranges once. The
original single-column view remains available through a saved preference. The default view places
the previous and current versions in separate columns.

A direct index maps unified rows to their comparison pairs. Unified rendering reads both original
line numbers and word highlights through this index. Both comparison views share the highlighted
span builder. Unified rows distinguish previous replacement blocks from their new lines. Compact
wave separators use the existing folding ranges, expansion messages, and fixed row heights.

The comparison view virtualizes both columns with the existing source-row cache. Scroll messages
synchronize their vertical offsets while retaining independent horizontal offsets. Each tab keeps
separate positions for the two comparison views. Shared folding maps unchanged ranges into both
projections. Expanding either column expands the same source range in both columns and the unified
view. Connector drawing visits only blocks intersecting the viewport.

Document preparation merges adjacent changes into status ranges for the scrollbar overview. Folding
projects these ranges into visible rows. Two-column overviews reuse the projected change blocks.
Cached canvas geometry keeps marks independent of scrolling and refreshes after content, folding,
font size, or viewport changes. A passive layer draws marks beside the scrollbar handle and forwards
pointer input to the existing scrollable widget.

Each selected project uses one background index worker. Opened folders take priority over bounded
breadth-first traversal. Cached directory metadata appears before refresh results. Atomic disk
snapshots survive restarts, while a small memory cache preserves recent projects and expanded paths.
Worker cancellation and separate index generations isolate project switches. Failed reads preserve
cached listings. Delayed loading messages apply only to uncached requests. Cache writes never change
project files or store their contents.

The index worker maintains its entry count incrementally and prunes only the refreshed subtree.
Cache serialization borrows directory entries and streams bounded JSON into an atomic temporary
file. It avoids a duplicate tree and a complete serialized buffer. Full event queues remain
cancellable. Closing the receiver cancels further traversal. The session worker uses its own thread
so it cannot hold the asynchronous runtime's blocking pool open during shutdown. The app cancels the
index worker after saves finish and before it exits.

Source previews build rows for the current viewport and a surrounding buffer of stable blocks. Keyed
rows preserve shaped text when the visible range moves. Unchanged blocks reuse their layout.
Content, folding, language, font size, and available bounds invalidate that layout. Fixed line
heights keep the scroll extent stable. The source-row widget uses Iced's advanced API to retain
overlapping rows during scrolling and resizing. It also forwards pointer events to collapsed-range
buttons.

Source blocks advance eight rows at a time to limit simultaneous text preparation. Scrolling retains
borrowed syntax spans without adding selection fragments. Pointer text layout initializes only when
a click or selection drag needs a character position. Vertical scrolling draws each source row once.
Horizontal scrolling retains separate clipping for source text and fixed gutters.

Source text and pointer layout share the platform's code font. macOS uses Menlo, and Windows uses
Consolas. Linux retains the renderer's monospace family. Explicit platform families avoid repeated
fallback searches when the renderer's default monospace font is unavailable. See
[the scroll performance audit](performance.md) for measurements and reproduction commands.

Opening a file first publishes plain text, then syntax colors, then Git comparison lines. Blocking
workers prepare each document. Comparison reuses the current file's highlighted lines. An overlaid
progress bar leaves the code viewport size unchanged. Shared immutable documents keep background
preparation separate from visible content. Stage and generation guards reject results from closed
tabs or replaced projects.

File tabs own separate source documents, loading states, and scroll offsets. Selecting tabs reuses
documents without copying their contents. Stable request identifiers route background results to
their original tabs. Closed tabs reject pending results. Project generations isolate refreshed and
replaced projects. Refresh preserves current tabs and restarts their pending reads. Switching
projects moves the open tabs, closure history, and active tab into an in-memory stash keyed by the
project root. The stash retains the four most recent roots and restores their state when a project
returns. Restored previews restart suspended, failed, and pending reads under fresh generations.
Closing the application discards the stash. Inactive working files refresh when selected. Commit
tabs retain their original revision and comparison source.

Closed-tab documents share a 16 MiB memory budget, with recent documents retained first. Stashed
projects reuse the same suspension under one 16 MiB budget each. Protected editors never suspend
because they hold the only copy of unsaved text. The last 20 closures keep their source identity,
offsets, part cursors, and compact folding state. Eviction releases prepared text and folding
projections. Background reopening reads original files or Git revisions rather than additional
source snapshots. Matching fingerprints restore expanded blocks. Changed large files restart at the
first part. Document preparation measures owned buffer capacities off the interface thread. The
budget excludes allocator overhead, active tabs, and renderer resources.

File icons and interface icons retain canvas geometry between draws. Icon identity, resolved color,
appearance, and dimensions invalidate the relevant cache. Widget removal releases its geometry.
Comparison assembly moves prepared lines instead of copying their source strings and syntax spans.

Each tab caches its collapsed-line projection. Only projection changes scan the document; scrolling
builds rows from the cached projection. Expanding a range preserves all original source lines.
Restoring the complete file restores its previous scroll position. Changed document fingerprints
rebuild the projection and reset its expanded ranges. One saved preference controls unchanged-code
folding across all tabs. Loaded, restored, and newly prepared documents receive that preference.
Expanded ranges and scroll positions remain specific to each tab.

The local `iced_widget` patch keeps scrollbar handles usable with very large content. Handles have a
28-pixel minimum, limited to half the available rail in very small panels. Offset calculations use
the remaining handle travel, preserving accurate dragging at both ends. The patch applies to all
scrollable panels and preserves native wheel and touch behavior. See
[the patch notes](../vendor/iced_widget/README.md) for its source version and update policy.

Project trees use 24-pixel rows, 14-pixel text, 16-pixel icons, and 20-pixel nesting increments.
Full filenames remain available through horizontal scrolling. Folder selection remains independent
from the opened preview. Recent project caches preserve the selected entry.

Spaces contain named projects and have no directory of their own. Each project owns one directory
path. The application keeps space drafts separate from saved state until confirmation. Folder
pickers return multiple directories. Request identifiers prevent canceled drafts from receiving
stale selections. Shared modal composition blocks interaction with the underlying view. Legacy
directory groups migrate to spaces without losing folders or preferences. Storage preserves the
original configuration before migration.

`app/project_add/` owns source choices, destination drafts, and guarded clone requests.
`infrastructure/project_clone/` validates remote URLs, reserves new folders, and runs bounded Git
clones. Only successful results enter saved projects or space drafts. The interface maps typed
errors to localized messages. Space folders determine the suggested parent when one parent is most
common. An ambiguous or empty list uses the home directory's `QIWE Code` folder. Workspace startup
creates that folder. Isolated data directories contain their own fallback folder.

Clipboard writes precede confirmation for footer paths and commit hashes. Each control tracks its
own request counter to reject stale completions and timers. Both use the same two-line tooltip and
two-second success state.

The shared `ui/reorder` widget handles project dragging, drop indicators, and edge scrolling. Its
grouped mode paints the dragged project, closes its original row, and outlines the insertion gap.
The widget maps drop coordinates to the compacted list. During a space drag, the layout keeps just
the space headings and pinned projects visible. The widget restores the original layout on release
or cancellation. The domain validates the insertion anchor and duplicate folders before moving
project memberships. The expand arrow and settings button slide in when the pointer enters the space
heading. They leave no gap when hidden. Domain space moves preserve selection. Application
coordination remaps collapsed indices and saves without reloading the selected project. It defers
row clicks until release and preserves trailing action buttons. Space forms reorder their drafts.
Sidebar drops update domain order and save immediately. Both paths preserve the selected directory
and existing project metadata. Project metadata includes a persistent pinned flag. Sidebar rendering
moves pinned rows above the spaces without changing membership or selection. The shared reorder
widget also handles file-panel icons. Their saved order determines the panel selected at startup and
after project changes.

Git history uses bounded pages with frozen revision hashes and continuing graph lanes. Scrolling
loads older pages and preserves the current position. Search continues loading until history ends or
the query is cleared. Request identifiers reject pages from previous directories or branch
selections. The interface builds only visible commit rows and a small surrounding buffer. Local
branches, remote branches, and tags share validated reference reads. Nested pane grids resize the
Git columns. The changed-files column exists only while a commit is selected. Closing the column
invalidates pending file-list requests. Commit titles use measured single-line truncation with
cached text layouts.

Repository discovery inspects the opened directory and its immediate child directories. Child
directory links are excluded. Worktree metadata files remain supported. Each working change belongs
to the deepest discovered root. Parent repository status cannot duplicate a child's changes.

Project history merges repository streams in bounded pages. The merge compares commit timestamps
while preserving each repository's topology. It refills an exhausted stream before selecting the
next row. Every cursor freezes revision hashes and retains unread rows. Branch keys, commit keys,
and graph lanes include repository paths. Clones with identical hashes retain separate identities.
Partial repository failures remain visible without replacing successful repository data.

Multiple repositories initially show all references in one history. Selecting a branch filters
history to its repository. The all-repositories control restores the merged history. Pipeline
accounts follow the selected repository; the first discovered repository is the default.

`app/branch_selection.rs` owns branch selection independently from the history filter. Selection
keys contain repository roots and full references. Folder targets resolve their current descendants
at click time. `ui/branch_selection.rs` captures modifier clicks and forwards ordinary controls
without changing their pointer behavior. Its workspace wrapper clears selection on other clicks
while preserving selected-row context menus and modal controls. Repository refresh prunes obsolete
references. Project changes and window focus loss clear selection.

`app/modules/git/git_actions/bulk.rs` snapshots confirmed batches and executes validated operations
sequentially in their owning repositories. The existing pending flag serializes batches with
individual Git writes. Failed results retain only failed targets for explicit retries. Generation
and request guards isolate obsolete results. `modules/git/view/bulk.rs` presents localized menus,
branch lists, remote choices, and errors.

Git actions use typed operations and validated full references. Dialog drafts remain available after
failures. One pending operation blocks duplicate submissions. Request identifiers and repository
roots reject stale results. Successful actions refresh repository data, source tabs, and directory
listings. Git subprocesses have a 180-second deadline and bounded output. Selected-branch updates
permit only fast-forward changes. Checkout requires clean files. Deletion requires confirmation and
does not force local branch removal. Git actions use Git's configured authentication separately from
pipeline API accounts. See [Git actions](git-actions.md).

Pipeline responses include full commit identifiers. History matches active runs against those
identifiers. Visible Git or pipeline panels refresh loaded data every 30 seconds. Request guards
prevent overlapping loads, and generation identifiers reject stale responses. Failed loads stop
automatic polling.

`app/pipeline_cache.rs` retains successful pipeline lists for eight recently used repositories in
memory. Keys combine the local repository root with the complete remote identity. Restored lists
remain visible during background refresh. Temporary read failures retain these lists and stop
polling. Access failures and account changes clear the session cache. The cache excludes credentials
and does not persist to disk. Generation and request guards also apply to cache writes.

Pipeline rows project GitLab stages or individual GitHub jobs into status icons. GitLab supplies
stage statuses. Domain aggregation covers missing statuses and keeps unsuccessful or unfinished jobs
visible. Connectors indicate display order, not inferred dependencies. Popup targets use stage names
or job identifiers and reuse existing capability checks and actions.

The list requests summaries for its visible rows and one following row, with two concurrent reads.
Request and project identifiers reject obsolete responses. Completed summaries reuse their cache
until their run status changes or an explicit refresh occurs. Active visible summaries refresh every
ten seconds. Failed reads retain cached content and stop automatic retries for that run. Opening
complete details reuses cached jobs and starts a fresh read. Project changes, remote changes, and
sign-out clear both caches. Missing popup targets close after refresh.

GitLab job reads use GraphQL to preserve stage order and obtain current action capabilities. GitHub
job reads use REST pagination for the latest attempt. GitHub has no stage entity. Job requests stop
at 1,000 jobs, 100 stages, or 45 seconds. Incomplete responses never become successful partial
lists. Visible job details refresh every ten seconds without clearing cached rows. Errors stop
automatic job polling. Selection and project identifiers reject stale reads and action responses.
Pending actions block duplicate submissions. Provider writes use authenticated POST requests to
endpoints derived from the repository remote. Returned browser URLs never determine action
destinations. Actions share credential serialization and are never retried automatically after a
response failure.

Authentication uses direct HTTPS requests through Reqwest and Rustls. Provider authentication and
deployment share private file storage in `infrastructure/secret_files.rs`. Credential operations run
on blocking workers. The session store shares successful reads, missing accounts, and access
failures across service clones. Explicit retries clear only cached failures for the selected
account. Successful writes and deletions update the session cache. Failed mutations block cached
credential use until an explicit retry. Session credentials use the existing zeroizing secret type
and never enter workspace files. Token refresh, storage, and sign-out share a mutex. Cancellation
waits for active credential writes before releasing that mutex. Authorization results carry request
identifiers and cannot replace newer dialog state. Secrets have redacted debug output and zeroize
their owned buffers when dropped. Dependencies may retain internal copies during requests or
rendering. Workspace metadata never contains credentials. See
[authentication setup](authentication.md) for provider registration and protocol details.

## Bundled modules

`modules/catalog/` defines stable module identifiers and the bundled catalog. Each entry declares
its system origin. Git, Pipelines, Terminal, Docker, Kubernetes, and Deployment are enabled by
default. The activation switches persist disabled identifiers in preferences. Unknown identifiers
remain intact. Disabling stops subscriptions, hides controls, and invalidates asynchronous results.
Configuration remains intact. Disabling Terminal ends its sessions. Disabling Deployment cancels
transfers and clears its queue. Submitted Git and provider writes can finish externally; enabling
never resubmits them. Module availability alone does not start a terminal process.

Git owns history, selection, and action state under `modules/git/`. Pipelines owns run and job state
under `modules/pipelines/`. Their views accept explicit read-only projections and emit module
events. Host coordination remains in `app/modules/`. Shared repository discovery supplies provider
endpoints independently of Git history. Shared file readers support the editor.

`app/modules/` owns panel visibility and host event routing. It maps module subscriptions into
application messages. `ui/modules.rs` projects the catalog into settings and passes presentation
values to module views. `Panel::Module` connects module panels to the existing resizable workspace.
Each bundled module keeps its implementation under `modules/<name>/`. Shared application code
retains its layers. No module marketplace exists.

The Docker module owns connection selection, paginated inventories, operation forms, and bounded
Docker CLI tasks. Log and inspection dialogs own cancellable read tasks and paginated results. Only
the Compose project dialog requests a relationship graph. The graph adapter filters containers by
their exact project label before inspection. The dialog keeps its own selection and viewport. The
layout preserves existing node slots across refreshes. The canvas tracks pan, zoom, and manual node
positions. The module refreshes visible lists and rejects stale completions using request
identifiers. The host opens a terminal tab for explicit Docker shell requests using separate
executable arguments. See [Docker operations](modules.md#docker). The registry browser belongs to
Docker and accesses registry endpoints independently of the daemon. Kubernetes owns kubeconfig
selection, resource browsing, manifest previews, and streaming processes. The host routes image
references between both modules and attaches shell sessions to Terminal.

The local image reader decodes raster images and renders SVG files on bounded background workers.
Tab identifiers and project generations protect image results. The host releases image handles when
it stashes a project.

External modules install from local `.qiwe-module` packages without recompilation. Each module runs
as a separate process and speaks a line-delimited JSON protocol (`api: 1`) over stdin and stdout.
`domain/modules.rs` defines the manifest, permissions, placements, and the declarative widget tree.
`infrastructure/modules/` reads packages, installs versions under the application data directory,
persists the registry beside `workspace.json`, and runs module processes with bounded worker
threads. `app/modules/external/` keeps sessions, restart limits, and zone activation. The manifest
placement maps a module to one workspace zone: header, top, left, right, or bottom. Modules with the
same zone switch through tabs. `ui/external_module_panel.rs` renders widget trees with shared theme
components. Permissions are declarative and confirmed at installation. See
[ADR 0002](adr/0002-external-modules.md) and [modules](modules.md).

The [package store](package-store.md) shares module installation and theme validation with the
manual installers. Its infrastructure verifies catalog downloads, signed language archives, and
versioned payloads. One atomic registry update activates a group of language packages and themes.
Store settings expose discovery, package management and project-specific activation.

The terminal runtime starts only after an explicit open action. `modules/terminal/session/` runs the
default shell through `portable-pty` on Unix and pinned `xpty` on Windows. Its blocking workers
handle input, output, resizing, and child cleanup. Bounded channels connect those workers to the
application. An output subscription waits for data without periodic polling. Session identifiers
reject obsolete startup results, output, input, clipboard reads, and resize requests.

`modules/terminal/state/` keeps independent tabs with bounded `vt100` screens and shell sessions.
Each project owns its tabs and active selection. Its stored project directory identifies it across
sidebar reordering. Unique tab identifiers route startup, output, input, clipboard reads, and resize
events. Closing a tab or removing its project invalidates its identifier. Each running tab keeps its
output subscription across project switches and while the panel is hidden. The state exposes typed
events, tasks, and subscriptions without importing application state. `modules/terminal/view/`
renders cells, handles focus and selection, and encodes keyboard input. `modules/terminal/style.rs`
owns terminal colors and spacing while reusing shared theme tokens. The parser handles escape
sequences without exposing them as interface messages. Clipboard operations require explicit user
actions. Terminal contents never enter saved workspace data or diagnostics.

The panel heading's minus button hides the panel while retaining every session. A tab's cross
removes its session and selects a neighboring tab when needed. Closing the last tab hides the panel.
The plus creates a tab at the active project root. The file tree passes a directory directly to
shell startup. Opening an empty panel creates its first tab. Each tab searches its own retained
screen and history. See [the module guide](modules.md) for controls, resource limits, and platform
requirements. See [the module decision](adr/0001-bundled-modules.md) for the extension boundary.

## Window and graphics

`app/windows.rs` owns independent settings, connections, and servers windows and routes
window-specific closing and keyboard actions. The Iced daemon opens the workspace explicitly and
exits when that window closes. Settings reuses one window and keeps workspace navigation, tabs, and
scroll positions intact. Deployment reuses each of its two windows. Failed-save quit decisions
appear above content in every window. macOS and Linux keep native settings window controls. Windows
uses the existing application caption and resize handles, and every secondary window draws a
one-pixel frame around its content through `theme::secondary_window`.

On macOS, `app/native_menu.rs` projects localized workspace data into a native application menu.
`infrastructure/native_menu.rs` retains Muda menu objects on the AppKit event-loop thread. The
native callback sends menu selections to an Iced subscription. Iced installs the menu after the
workspace window opens and replaces it when the projected content changes. The callback rejects
obsolete item identifiers. Project actions resolve directory paths against the current space,
preserving selection after project reordering. The native menu dependency applies only to macOS. On
Windows, `app/menu_bar.rs` keeps the open menu in application state and `ui/screens/menu_bar.rs`
renders a File, View, Deployment, and Help bar at the left of the workspace header through the
shared anchored context menus. Opening a menu closes anchored menus, and any message other than
opening one closes it. Linux retains its sidebar controls.

The display name is QIWE Code. Embedded PNG pixels supply Windows and X11 window icons. Windows
builds embed an ICO resource through `winresource`. macOS bundles include the ICNS icon. Linux
packages include the PNG icon and desktop entry. The repository keeps the generated source artwork
in `assets/`. The `png` crate decodes the embedded window icon without filesystem access.

The window opens at 1440 × 920 pixels. Its minimum size is 1080 × 720 pixels. It preserves native
window controls on macOS and Linux. Windows uses application-drawn caption controls.

On macOS, content extends into the native title bar. The workspace header matches the width of the
side toolbar. A horizontal divider separates the header from the sidebar and workspace panes. Drag
the header's empty area to move the window. Double-click its empty area to maximize or restore the
window. On macOS, the app updates the window frame over 240 milliseconds and redraws between
updates. The app changes the frame immediately when Reduce Motion is enabled. Linux keeps its native
title bar.

`ui/panel_slide` provides directional viewports for workspace panels. `app/panel_motion` coordinates
the shared timing and retains outgoing panels during transitions. The workspace keeps saved panel
dimensions and module runtimes independent of viewport size. The workspace toolbar sits outside the
animated panel layout. The shared modal layer animates dialog entry and dismissal. Interface
preferences control these transitions.

The workspace header toggles the spaces sidebar. Its content keeps the saved width and slides behind
a shrinking viewport. The sidebar uses the shared resize handle and saves its width on release. On
macOS, the native window controls align with the center of each window header. The left sidebar
toggle stays beside those controls. The right sidebar toggle sits immediately after Settings.
Settings and deployment windows use a 40-pixel header on macOS and Windows.

A short divider marks the boundary between the header controls and the workspace title. The
workspace title starts with a folder icon. Settings sits to the right of Refresh.

Windows disables the native title bar and places minimize, maximize, restore, and close controls in
the application header. The controls sit at the right edge and align with the center of the header.
`ui/window_chrome.rs` keeps these controls above dialogs and provides edge and corner resize
handles. Window tasks use safe Iced APIs. Resize events update the maximize icon. Maximized windows
disable resize handles without replacing the content widget tree. Restored Windows windows reserve
the right resize strip outside content. This keeps scrollbar clicks and wheel events outside that
strip. Maximized windows return the strip's width to content. Layout tests exclude this strip from
the expected content width on Windows. Other platforms retain the full window width.

On macOS, renderer layers anchor their contents at the top left instead of stretching the previous
frame during resizing. AppKit requests redraws during live resizing. This policy preserves display
scaling and keeps the native window controls. Foundation and QuartzCore bindings provide safe access
to these native layer settings.

The default dark theme uses an opaque charcoal background (`#212121`) and navigation surfaces
(`#181818`). The optional light theme uses `#fafafa` and `#f0f0f0`. Headers, settings, and panel
gaps share the workspace background. Desktop colors never show through these surfaces.

The executable bundles QIWE, Islands, and Darcula. Settings persist the theme ID and appearance in
workspace metadata. The theme adapter validates files and copies them into the configuration
directory. The Iced theme carries resolved colors, fonts, metrics, and icon shapes to the interface.
Source highlighting retains semantic roles. Theme changes preserve document state and invalidate
cached drawing colors. See [theme files](themes.md) for the format and storage behavior.

The editor requests inline hints for visible source rows. Each label uses its source byte offset.
The view measures labels with the selected code font. It maps pointer positions back to source
glyphs for selection, editing, and navigation. The source buffer retains only the original text.

The Spaces sidebar contains navigation and projects on the selected side. A separate file panel sits
beside the source preview, with a vertical toolbar on its left. Flat content panes use subtle
separators instead of nested frames. macOS uses Helvetica Neue. Windows uses Segoe UI. Linux uses
the bundled sans-serif fallback. Source previews use the selected monospace font.

Selecting a project immediately opens its file panel. The file toolbar selects the project-files
mode directly. Project rows have no separate file button. Project selection preserves the sidebar.
Clicking an active file toolbar icon hides its panel. The resize widget keeps preview widgets in
stable child positions while panel visibility changes. Dragging updates the width in memory and
saves it on release. The view limits panel width to preserve source space without changing the saved
preference. File panel headings and file tabs share a common bottom edge.

`domain/shortcuts/` stores shortcut overrides and enforces unique effective combinations, including
defaults. Workspace normalization removes invalid or conflicting stored overrides. `app/shortcuts/`
records settings input and routes unhandled shortcuts to the correct window. `app/shortcuts/` also
detects two Shift presses within 300 milliseconds and opens the search-everywhere dialog, because
stored bindings express single combinations only. `ui/shortcuts/` converts physical keyboard events
without coupling stored preferences to Iced. Source selection widgets use the same preferences for
copy and select-all actions. The macOS menu suspends its accelerators while settings records a
shortcut.

`domain/search/` ranks incremental search queries over file names and project-relative paths with a
subsequence matcher. `app/search_everywhere/` builds result rows from the background directory tree
and every space's projects, and activates them by opening files or switching projects. The dialog
interlocks with the other workspace dialogs like Go to Line. `ui/screens/search_everywhere/` renders
the popup and routes popup keys before the focused search input.

Terminal, Docker, Kubernetes, Git, and Pipelines share one optional bottom panel position. The
workspace guide lists platform-specific keyboard shortcuts. Middle-click closes the targeted tab.

The launcher tries these backends in order:

| Platform | Backend priority           |
| -------- | -------------------------- |
| macOS    | Metal, Vulkan, OpenGL      |
| Windows  | Vulkan, DirectX 12, OpenGL |
| Linux    | Vulkan, OpenGL             |

Each attempt uses a separate process. Only graphics initialization failures trigger another attempt.
The macOS fallback paths require external Vulkan/MoltenVK or ANGLE runtimes. The application does
not bundle those runtimes. Normal macOS startup uses Metal.

### Shared Iced components

The workspace and module views use the same controls from `ui/theme`. The theme sets
`CONTROL_RADIUS` to five logical pixels for rectangular controls, cards, and menus. Native window
corners and round switch handles keep their platform or widget geometry.

Use `text_field` for forms and `compact_field` for toolbars and dense lists. Use `labeled_field` to
place a label above its control. Use `multiline_field` for editable messages. The source editor uses
`code_editor` with its own font, syntax colors, and editing commands. The source editor stays
borderless while editing. Form and toolbar fields use an accent outline for focus. Use
`validated_input` when validation identifies a specific field. The error outline thickens when that
field has focus. Show the corresponding error message beside the field or in its form.

Use `Select` for standard and compact lists, `switch` for switches, and `checkbox` for checkboxes.

Use `text_button` for standard actions and `compact_button` for actions in toolbars and dense
panels. Both constructors apply the secondary style by default. Use `primary` for the main action,
`secondary` for other form actions, and `danger` for destructive confirmations. Use
`ui::presentation::IconButton` for icon actions. It sets the click area, icon size, and tooltip. Use
the horizontal and vertical dividers from the same module. Menus and lists use selection-aware row
styles. The theme also styles checkboxes, switches, sliders, scrollbars, and tooltips.

Use `ui/modal` for workspace and module dialogs. The shared panel sets padding, border, background,
and shadow. The backdrop dims the underlying window. Each dialog supplies its content and maximum
width. Use the shared title and right-aligned action row. Place Cancel before the primary or
destructive action. Docker forms keep their action row visible while the fields scroll.

Tab and Shift+Tab cycle through editable fields in a dialog and reveal the focused field. Use
`ui::focus::form` around an embedded form to enable the same behavior after a field receives focus.
Search Everywhere uses Tab to switch search scopes. The source editor handles Tab through its
editing commands.

## Application updates

`app/updates` coordinates release checks, downloads, workspace persistence, and restart requests.
Successful installation handoff terminates the updating process from its background installation
worker. After the latest workspace save succeeds and the helper confirms readiness, the worker stops
all terminal sessions before exiting. OS termination releases the installer lock without depending
on GUI events or background-worker destruction. Failed handoffs retain the running application. Its
session schedule checks hourly and allows focus-triggered checks after a 15-minute cooldown. Failed
checks use the same 15-minute retry delay. A minute subscription evaluates wall-clock deadlines
locally, including after suspension. Manual checks bypass cooldowns but retain in-flight guards.
Automatic checks refresh available offers and pause during download, save, or installation.
`domain/update` carries verified release metadata and separate display notes.
`infrastructure/updates` verifies signed manifests, stages packages, and installs updates after
shutdown. `ui/updates` presents a dialog from the header and shows embedded release notes after an
update restart. The startup entry point handles installer and cleanup processes before starting the
graphics launcher. See [application updates](updates.md) for trust boundaries, package limits, and
recovery behavior.

## Accessibility

The interface provides keyboard access through remappable shortcuts, visible focus, and Escape
handling on every surface. Screen readers cannot consume the interface: Iced renders into one GPU
surface, and the pinned Iced version carries no AccessKit integration. The limitation, its cause,
and the revisit criteria are recorded in [ADR 0004](adr/0004-accessibility.md).

## Localization

The executable embeds shared English, Russian, and Spanish catalogs from root `locales/`. Each
bundled module owns its translations under `modules/<name>/locales/`. The shared localizer combines
the resources and rejects duplicate message identifiers. The interface uses the saved language and
defaults to English. Command-line output uses `QIWE_LANG` (formerly `IWE_LANG`) and defaults to
English. Missing messages fall back to English, then to localized fallback text. The interface never
displays translation keys or technical diagnostics.

Platform-only typed keys compile only for their target platform and catalog tests. The key macro
applies platform conditions to variants, lookup arms, and the test registry. Tests retain every
catalog entry on every platform.

Unit tests verify catalog completeness, translated layouts, persistence, repository reads, previews,
and asynchronous selection. They also verify native material state and graphics fallback behavior.
Headless tests cannot verify native material appearance. Check appearance with a local application
run. See [workspace behavior](workspace.md) for feature limits and provider authentication.

### Project package management

An installed language package reads the project graph and prepares package-manager arguments. The
dependency panel binds a review to its workspace member. The process layer compares the reviewed
files, runs the confirmed command, and returns actual changes. The panel reloads its graph after
completion. Yarn source requests verify the lockfile checksum and extract to a profile-local,
read-only cache.

### Editable text buffers

`domain/language` defines language identities, UTF-16 positions, validated edits, and Markdown fence
projections. `domain/language/tagged_styles` identifies imported CSS templates from the TypeScript
syntax tree. It retains host UTF-16 positions and restricts completion edits to literal CSS spans.
`infrastructure/language_server` caches one active host syntax tree and runs parsing on a worker.
`infrastructure/language_server` discovers local programs and maintains bounded LSP transports and
project sessions. `infrastructure/formatter` selects project tools and runs bounded standard-input
formatting without rewriting source files. `app/editor` coordinates asynchronous language requests
and rejects obsolete results. `ui/editor` renders completion, definition, and diagnostic surfaces.
See [code assistance](language-servers.md) for supported programs and current limitations.

Language packages can add methods when a project contains the configured tool and its configuration
file. An explicit disable setting takes precedence. A changed tool selection invalidates the cached
server session. The editor accepts the first successful formatting response, including an empty edit
list.

Workspace edit previews distinguish a new path from an existing empty file. The journal records
absence on each side of a creation or undo. Creating a file requires an unused destination.
TypeScript move actions request a proposal from the project compiler before any file creation.

Language packages describe their debug adapters and transports. The editor owns launch selection,
cancellation, and source navigation. `infrastructure/debugger` drives local debug adapters and reads
their stack frames and variables. It shares bounded message framing with the language server client.

`domain/editor` shares immutable text snapshots across saves, bounded undo history, searches, and
language requests. Each edit creates a new snapshot. Workers retain the revision they received.
`app/editor` coordinates native text actions, debounced saves, save snapshots, and failed-save
decisions. Autosave timers carry unique revisions and ignore superseded or closed buffers.
Completion tokens protect newer drafts. Navigation flushes pending snapshots before releasing
buffers. Failed writes stop automatic retries. Remote saves wait for the deployment queue before
submission. `ui/editor` renders Iced text editors with synchronized line numbers. Color swatches use
visible glyph positions. The color picker edits one literal through the existing document history.
The renderer requests syntax colors through the last visible line. One background worker parses
editable text in blocks and retains multiline parser checkpoints. Each buffer accepts colors only
for its current snapshot and language. Its gutter reads visible layout runs through the local
widget's read-only inspection API. Editable local documents use a separate bounded line comparison
against the Git baseline. Each result carries the project generation, tab identifier, request
number, and text snapshot. The gutter resolves visible layout runs to changed ranges and deletion
anchors. Uncommitted-file sources use separate tabs and retain the comparison viewer.
`infrastructure/editor` replaces local files through temporary files after checking the saved
baseline. Server saves use typed deployment operations and completion effects. The module does not
import application state. Save completions carry operation tokens and never replace newer draft
text.

Workspace preferences store one view mode for all Markdown tabs. The workspace parses the active
editor snapshot for the formatted view. Read-only tabs use the loaded source text. The workspace
reuses the parsed document until the source changes. Switching modes keeps the same editor buffer.
The formatted view uses shaped text to select and copy content across Markdown blocks. The preview
keeps its selection separately from the editor and clears it when the source snapshot changes.

`app/tabs.rs` records project-relative local tab paths, comparison mode, and the active tab in
workspace metadata. It reopens the remembered tabs when their project becomes active. Normal exit
flushes pending editor writes, then waits for workspace metadata to save. On macOS, QIWE fades out
the workspace window with a 240-millisecond AppKit animation. QIWE skips the fade when Reduce Motion
is enabled. QIWE releases the local endpoint and exits directly to bypass AppKit window teardown.
Window teardown can block on a WindowServer permission check. Secondary window closure keeps the
workspace running.

### Local project file operations

`app/files/operations.rs` owns file commands, confirmation forms, and the in-memory file clipboard.
The app finishes affected editor saves before it starts a background file operation. It blocks
project changes while the operation runs. A move updates working-tab paths and editor save targets.
A completed operation starts a new file index session and refreshes Git status.

The file adapter checks project boundaries and rejects symbolic links, including Windows reparse
points. The adapter stages copies beside the destination and publishes them with an exclusive
rename. The platform must support exclusive rename. Path checks validate observed filesystem state.
They cannot isolate the project from simultaneous changes by external processes.

`infrastructure/editor/workspace_edits` validates language-server rename edits against project files
and open drafts. The app presents the affected paths and replacement counts. Grouped edits and
ordinary editor saves share a profile writer lock. A private journal records the old and new text
before files change. Startup recovers interrupted renames before loading workspace metadata. Each
participating editor history entry identifies the group for linked undo and redo.

### Source text search

`domain/text_search` compiles bounded regular expressions and records source positions.
`infrastructure/text_search` scans local files with cancellation, exclusions, and bounded results.
`app/text_search` coordinates debounced requests, live buffers, navigation, and replacement. Request
identifiers reject obsolete completions. Project changes cancel searches. `ui/screens/text_search`
renders file controls, project results, and contextual previews. Editor replacements reuse document
undo history and conflict-checked autosave. The serialized Search shortcut now opens file search.
Double Shift retains search everywhere. A conflicting legacy assignment disables the new default and
shows a settings warning.
