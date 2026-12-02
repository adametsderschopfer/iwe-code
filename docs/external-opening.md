# External file opening and deep links

QIWE Code accepts open requests from outside the application. Opened files appear in the running
application. A file opens inside the project that owns it, or on its own when no project owns it.

## Request sources

| Source        | Behavior                                                 |
| ------------- | -------------------------------------------------------- |
| Command line  | `qiwe /path/to/file.md` or `qiwe "qiwe://open?path=..."` |
| macOS events  | Finder open-with commands and `qiwe://` links            |
| Second launch | The new process forwards its requests and exits          |
| Drag and drop | Dropped files behave like command-line files             |

Each source produces the same request. Requests that arrive before the workspace loads wait in a
queue.

## Opening rules

- A file inside a project directory opens with that project selected.
- Nested projects win, so the most specific project matches.
- A file that no project owns opens on its own tab without a project.
- A missing file shows a notification.

## Deep links

| Link                                   | Effect                         |
| -------------------------------------- | ------------------------------ |
| `qiwe://open?path=/abs/path/file.md`   | Open the file                  |
| `qiwe://project?path=/abs/path/folder` | Switch to the existing project |

- New links use `qiwe://`. Existing `iwe://` links open the same files and projects.
- The `path` value must be an absolute file-system path.
- Unknown actions and relative paths are ignored.
- A project link shows a notification when no space holds that project.

## Single instance

The process that opens the window binds a local endpoint in the settings directory. Later launches
forward their requests to that endpoint and exit. A launch without requests forwards a focus
request, so a second launch raises the running window. macOS also delivers open events directly to
the running application.

The endpoint is private to your account. The Unix socket and its directory restrict access to the
current user, and connecting requires write permission on the socket file. The Windows named pipe
reserves its name for the first instance, rejects remote clients, and caps payload size. Shared
systems remain an open limitation: the pipe's access control cannot be narrowed to one user without
security-descriptor access outside the supported safe APIs. Payloads are size-capped on every
platform.

On Windows, Iced starts its Tokio runtime before the application creates the named pipe. The
application opens a window only if it starts the primary instance.

## Window inspection

The MCP window tool sends an authenticated request through the same endpoint. The window process
generates a new random key when it starts. It stores the key in the data directory's private secrets
store. The server checks the key before asking the window for its current state. The request and
reply are bounded. The query never raises the window or changes navigation. See
[MCP window state](mcp.md#live-window-state) for the response and text limits.

## Platform registration

- macOS bundles declare the `qiwe://` and `iwe://` schemes and text document types in `Info.plist`.
- The Windows installer registers the `qiwe://` and `iwe://` schemes and the application entry for
  the current user under `Software\Classes`.
- The Linux desktop file declares both `x-scheme-handler/qiwe` and `x-scheme-handler/iwe`.

## Limitations

- macOS open events need the released bundle. The bare development binary accepts files and links
  through the command line.
- Windows file associations stay manual. Users pick QIWE Code through the Open With dialog once, and
  Windows remembers the choice.
- Linux users register the desktop file with `xdg-mime default` or a matching desktop tool.
