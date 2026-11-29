use super::*;

#[tokio::test]
async fn late_startup_and_input_preserve_a_finished_commands_buffered_output() {
    use crate::modules::terminal::{Event, State, Status};
    use iced::futures::{StreamExt, stream};

    let mut terminal = State::default();
    let first = Some(Path::new("first"));
    let second = Some(Path::new("second"));
    let _ = terminal.update(Event::Start, first, &Default::default());
    let request = terminal.active.unwrap();
    terminal.switch_project(first, second);

    let (controls, input) = mpsc::sync_channel(1);
    drop(input);
    let (writer, output) = tokio::sync::mpsc::channel(2);
    writer
        .try_send(Output::Bytes(b"final output".to_vec()))
        .unwrap();
    writer.try_send(Output::Closed).unwrap();
    let (stop, _) = mpsc::channel();
    let session = Arc::new(Session {
        controls,
        output: tokio::sync::Mutex::new(output),
        stop,
    });
    let _ = terminal.update(
        Event::Started(request, Ok(session)),
        None,
        &Default::default(),
    );
    let _ = terminal.update(
        Event::Input(request, b"x".to_vec()),
        None,
        &Default::default(),
    );
    let mut subscriptions = iced::advanced::subscription::into_recipes(terminal.subscription());
    let mut events = subscriptions
        .pop()
        .unwrap()
        .stream(Box::pin(stream::pending()));
    while let Some(event) = events.next().await {
        let _ = terminal.update(event, None, &Default::default());
    }
    terminal.switch_project(second, first);
    let tab = terminal.active_tab().unwrap();
    assert_eq!(tab.status, Status::Exited);
    assert_eq!(tab.parser.screen().contents(), "final output");
}

#[cfg(windows)]
#[tokio::test]
async fn shell_starts_without_cursor_reply_and_drains_output_before_closing() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().to_path_buf();
    let executable = Path::new(&std::env::var("SystemRoot").unwrap()).join(r"System32\cmd.exe");
    let mut system = CommandBuilder::new_default_prog();
    system.env("ComSpec", executable);
    let mut command = fast_command(system);
    assert!(!command.is_default_prog());
    command.args(["/Q", "/C", "echo FINAL-OUTPUT"]);
    let session = tokio::task::spawn_blocking(move || {
        Session::spawn(&path, 24, 80, command, Lifetime::default())
    })
    .await
    .unwrap()
    .unwrap();
    let mut output = Vec::new();
    tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            for event in session.next().await {
                match event {
                    Output::Bytes(bytes) => output.extend(bytes),
                    Output::Closed => return,
                    Output::Failed => panic!("terminal worker failed"),
                }
            }
        }
    })
    .await
    .unwrap();
    assert!(String::from_utf8_lossy(&output).contains("FINAL-OUTPUT"));
}

#[tokio::test]
async fn custom_shell_accepts_input_and_reports_output_and_exit() {
    let directory = tempfile::tempdir().unwrap();
    #[cfg(unix)]
    let (executable, arguments) = (
        "/bin/sh".to_owned(),
        shell_words::join([
            "-c",
            "printf 'READY\\n'; read value; printf 'RESULT:%s\\n' \"$value\"; pwd",
        ]),
    );
    #[cfg(windows)]
    let (executable, arguments) = (
        Path::new(&std::env::var("SystemRoot").unwrap())
            .join(r"System32\cmd.exe")
            .to_str()
            .unwrap()
            .to_owned(),
        "/D /Q".to_owned(),
    );
    let shell = TerminalShell {
        profile: TerminalProfile::Custom,
        executable,
        arguments,
    };
    let path = directory.path().to_path_buf();
    let session = tokio::task::spawn_blocking(move || {
        Session::start(&path, 24, 80, Lifetime::default(), &shell)
    })
    .await
    .unwrap()
    .unwrap();
    #[cfg(unix)]
    session.input(b"hello-terminal\r".to_vec()).unwrap();
    #[cfg(windows)]
    session
        .input(b"echo RESULT:hello-terminal\r\ncd > terminal-cwd.txt\r\nexit\r\n".to_vec())
        .unwrap();
    let mut output = Vec::new();
    tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            for event in session.next().await {
                match event {
                    Output::Bytes(bytes) => output.extend(bytes),
                    Output::Closed => return,
                    Output::Failed => panic!("terminal worker failed"),
                }
            }
        }
    })
    .await
    .unwrap_or_else(|_| {
        panic!(
            "terminal did not close: {}",
            String::from_utf8_lossy(&output)
        )
    });
    let output = String::from_utf8_lossy(&output);
    assert!(output.contains("RESULT:hello-terminal"), "{output}");
    let expected = std::fs::canonicalize(directory.path()).unwrap();
    #[cfg(unix)]
    assert!(
        output.contains(expected.to_string_lossy().as_ref()),
        "{output}"
    );
    #[cfg(windows)]
    {
        // cmd may print an 8.3 path. Compare filesystem identity, not its spelling.
        let actual = std::fs::read_to_string(directory.path().join("terminal-cwd.txt")).unwrap();
        assert_eq!(std::fs::canonicalize(actual.trim()).unwrap(), expected);
    }
}

#[cfg(unix)]
#[tokio::test]
async fn resize_reaches_the_pseudo_terminal() {
    let directory = tempfile::tempdir().unwrap();
    let mut command = CommandBuilder::new("/bin/sh");
    command.args(["-c", "read value; stty size"]);
    let path = directory.path().to_path_buf();
    let session = tokio::task::spawn_blocking(move || {
        Session::spawn(&path, 24, 80, command, Lifetime::default())
    })
    .await
    .unwrap()
    .unwrap();
    session.resize(35, 110).unwrap();
    session.input(b"go\r".to_vec()).unwrap();
    let mut output = Vec::new();
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            for event in session.next().await {
                match event {
                    Output::Bytes(bytes) => output.extend(bytes),
                    Output::Closed => return,
                    Output::Failed => panic!("terminal worker failed"),
                }
            }
        }
    })
    .await
    .unwrap();
    assert!(String::from_utf8_lossy(&output).contains("35 110"));
}

#[test]
fn missing_project_directory_cannot_start_a_shell() {
    let directory = tempfile::tempdir().unwrap();
    assert!(
        Session::start(
            &directory.path().join("missing"),
            24,
            80,
            Lifetime::default(),
            &TerminalShell::default(),
        )
        .is_err()
    );
}

#[cfg(unix)]
#[tokio::test]
async fn dropping_the_session_stops_its_shell_without_blocking_the_caller() {
    let directory = tempfile::tempdir().unwrap();
    let marker = directory.path().join("stopped");
    let mut command = CommandBuilder::new("/bin/sh");
    command.env("IWE_TEST_STOP", &marker);
    command.args([
        "-c",
        r#"trap 'printf stopped > "$IWE_TEST_STOP.tmp" && mv "$IWE_TEST_STOP.tmp" "$IWE_TEST_STOP"; exit 0' HUP
printf ready
while :; do sleep 0.05; done"#,
    ]);
    let path = directory.path().to_path_buf();
    let session = tokio::task::spawn_blocking(move || {
        Session::spawn(&path, 24, 80, command, Lifetime::default())
    })
    .await
    .unwrap()
    .unwrap();
    tokio::time::timeout(Duration::from_secs(5), session.next())
        .await
        .unwrap();
    drop(session);
    tokio::time::timeout(Duration::from_secs(5), async {
        while !marker.exists() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(std::fs::read_to_string(marker).unwrap(), "stopped");
}

#[test]
fn fast_shell_uses_arguments_appropriate_to_its_executable() {
    #[cfg(unix)]
    let cases = [
        ("/bin/zsh", &["-f", "-i"][..]),
        ("/bin/bash", &["--noprofile", "--norc", "-i"][..]),
        ("/usr/bin/fish", &["--no-config", "-i"][..]),
        ("/opt/bin/pwsh", &["-NoProfile"][..]),
    ];
    #[cfg(windows)]
    let cases = [
        (r"C:\Windows\System32\CMD.EXE", &["/D"][..]),
        (
            r"C:\Program Files\PowerShell\7\pwsh.exe",
            &["-NoProfile"][..],
        ),
        (r"C:\Windows\System32\PowerShell.EXE", &["-NoProfile"][..]),
    ];
    for (program, arguments) in cases {
        assert_eq!(fast_arguments(Path::new(program)), Some(arguments));
    }
    assert_eq!(fast_arguments(Path::new("other-shell")), None);
}

#[test]
fn system_profile_uses_the_pty_defaults() {
    let mut default = CommandBuilder::new_default_prog();
    default.env("IWE_TERMINAL_TEST", "kept");
    let command = shell_command(&TerminalShell::default(), default).unwrap();
    assert!(command.is_default_prog());
    assert_eq!(
        command.get_env("IWE_TERMINAL_TEST"),
        Some(std::ffi::OsStr::new("kept"))
    );
}

#[test]
fn fast_profile_preserves_the_default_for_an_unknown_shell() {
    let mut default = CommandBuilder::new_default_prog();
    #[cfg(unix)]
    let directory = tempfile::tempdir().unwrap();
    #[cfg(unix)]
    {
        let shell = directory.path().join("shell-wrapper");
        std::os::unix::fs::symlink("/bin/sh", &shell).unwrap();
        default.env("SHELL", shell);
        assert!(default.get_shell().ends_with("/shell-wrapper"));
    }
    #[cfg(windows)]
    default.env("ComSpec", r"C:\tools\other.exe");
    let shell = TerminalShell {
        profile: TerminalProfile::Fast,
        ..Default::default()
    };
    assert!(shell_command(&shell, default).unwrap().is_default_prog());
}

#[test]
fn custom_profile_rejects_missing_and_relative_executables() {
    let directory = tempfile::tempdir().unwrap();
    for executable in [
        "project-shell".to_owned(),
        directory
            .path()
            .join("missing-shell")
            .to_str()
            .unwrap()
            .into(),
    ] {
        let shell = TerminalShell {
            profile: TerminalProfile::Custom,
            executable,
            ..Default::default()
        };
        assert!(Session::start(directory.path(), 24, 80, Lifetime::default(), &shell).is_err());
    }
}

#[cfg(unix)]
#[tokio::test]
async fn fast_bash_skips_the_rc_file_and_remains_interactive() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().to_path_buf();
    std::fs::write(path.join(".bashrc"), "touch bashrc-ran\n").unwrap();
    let mut system = CommandBuilder::new_default_prog();
    system.env("SHELL", "/bin/bash");
    let mut command = fast_command(system);
    command.env("HOME", directory.path());
    let session = tokio::task::spawn_blocking(move || {
        Session::spawn(&path, 24, 80, command, Lifetime::default())
    })
    .await
    .unwrap()
    .unwrap();
    session
        .input(b"touch interactive-command-ran; exit\r".to_vec())
        .unwrap();
    tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            for event in session.next().await {
                match event {
                    Output::Bytes(_) => {}
                    Output::Closed => return,
                    Output::Failed => panic!("terminal worker failed"),
                }
            }
        }
    })
    .await
    .unwrap();
    assert!(directory.path().join("interactive-command-ran").is_file());
    assert!(!directory.path().join("bashrc-ran").exists());
}
