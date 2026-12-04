//! Run the selected test without a shell and retain bounded output in memory.
use super::{Format, Test};
use crate::infrastructure::language_server::discovery;
use process_wrap::tokio::{CommandWrap, KillOnDrop};
use std::{
    collections::VecDeque,
    io,
    process::Stdio,
    time::{Duration, Instant},
};
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Outcome {
    Passed,
    Failed,
    NoMatch,
    Stopped,
}

#[derive(Debug, Clone)]
pub(crate) struct Report {
    pub outcome: Outcome,
    pub elapsed: Duration,
    pub output: String,
    pub failure: Option<(std::path::PathBuf, u32)>,
}

#[derive(Default)]
struct Output {
    tail: VecDeque<u8>,
    passed: bool,
    truncated: bool,
    failure: Option<(std::path::PathBuf, u32)>,
}
impl Output {
    fn find_failure(&mut self, line: &str, test: &Test) {
        use std::{path::Path, sync::LazyLock};
        static LINE: LazyLock<regex::Regex> = LazyLock::new(|| {
            regex::Regex::new(r"^(.+?):([0-9]+)(?::[0-9]+)?(?::(?:\s|$)|$)")
                .expect("Valid file location")
        });
        if self.failure.is_some() {
            return;
        }
        let line = line
            .split_once(" panicked at ")
            .map_or(line.trim(), |(_, rest)| rest.trim());
        let line = if let Some(frame) = line.strip_suffix(')').and_then(|s| s.rsplit_once(" (")) {
            frame.1
        } else {
            line.strip_prefix("at: ").unwrap_or(line).trim_matches('"')
        };
        let Some(found) = LINE.captures(line) else {
            return;
        };
        let source = &found[1];
        let decoded = url::Url::parse(source)
            .ok()
            .and_then(|u| u.to_file_path().ok());
        let path = decoded.as_deref().unwrap_or_else(|| Path::new(source));
        let Ok(line) = found[2].parse::<u32>() else {
            return;
        };
        let local = test.directory.join(path);
        let file = if local.is_file() {
            local
        } else if test.file.ends_with(path) {
            test.file.clone()
        } else {
            return;
        };
        if let Ok(file) = dunce::canonicalize(file)
            && file.starts_with(&test.workspace)
        {
            self.failure = line.checked_sub(1).map(|line| (file, line));
        }
    }
    fn append(&mut self, line: &[u8]) {
        const MAX: usize = 64 * 1024;
        self.truncated |= line.len().saturating_add(self.tail.len()) > MAX;
        let retained = &line[line.len().saturating_sub(MAX)..];
        let discard = (self.tail.len() + retained.len()).saturating_sub(MAX);
        self.tail.drain(..discard);
        self.tail.extend(retained);
    }

    fn record(&mut self, line: &[u8], test: &Test, stdout: bool) {
        if stdout
            && test.format == Format::Tap
            && let Ok(text) = std::str::from_utf8(line)
        {
            let text = text.trim();
            if let Some(rest) = text.strip_prefix("ok ")
                && let Some((number, title)) = rest.split_once(" - ")
                && number.parse::<usize>().is_ok()
                && (title == test.name
                    || title
                        .strip_prefix(&test.name)
                        .is_some_and(|v| v.starts_with(" # time=")))
            {
                self.passed = true;
            }
        }
        let go = matches!(
            test.format,
            Format::GoJson | Format::GoBenchmark | Format::GoPackage
        );
        if stdout
            && go
            && let Ok(event) = serde_json::from_slice::<serde_json::Value>(line)
        {
            let name = event["Test"].as_str();
            self.passed |= match test.format {
                Format::GoPackage => name.is_some() && event["Action"] == "pass",
                Format::GoBenchmark => {
                    let output = event["Output"].as_str().unwrap_or_default();
                    let mut columns = output.split_whitespace();
                    let measured = columns.next().map(|label| {
                        label
                            .rsplit_once('-')
                            .filter(|(_, cpu)| cpu.parse::<u32>().is_ok())
                            .map_or(label, |(name, _)| name)
                    });
                    let selected = |n: &str| {
                        n == test.name
                            || n.strip_prefix(&test.name)
                                .is_some_and(|suffix| suffix.starts_with('/'))
                    };
                    name.is_some_and(selected)
                        && (event["Action"] == "bench"
                            || (event["Action"] == "output"
                                && measured.is_some_and(selected)
                                && columns
                                    .next()
                                    .and_then(|n| n.parse::<u64>().ok())
                                    .is_some_and(|n| n > 0)))
                }
                _ => name == Some(test.name.as_str()) && event["Action"] == "pass",
            };
            if let Some(output) = event["Output"].as_str() {
                self.find_failure(output, test);
                self.append(output.as_bytes());
            }
            return;
        }
        if !go && let Ok(text) = std::str::from_utf8(line) {
            self.find_failure(text, test);
        }
        if stdout && matches!(test.format, Format::Libtest | Format::RustDoc) {
            let text = String::from_utf8_lossy(line);
            if let Some(result) = text
                .trim_end()
                .strip_prefix("test ")
                .and_then(|v| v.strip_suffix(" ... ok"))
            {
                self.passed |= if test.format == Format::RustDoc {
                    let result = result
                        .strip_suffix(" - compile fail")
                        .or_else(|| result.strip_suffix(" - compile"))
                        .unwrap_or(result);
                    result
                        .rsplit_once(" - ")
                        .is_some_and(|(_, item)| item == test.name)
                } else {
                    result == test.name
                };
            }
        }
        self.append(line);
    }
}

async fn capture(
    mut input: impl AsyncRead + Unpin,
    test: &Test,
    stdout: bool,
) -> io::Result<Output> {
    let mut output = Output::default();
    let mut line = Vec::new();
    let mut block = [0; 8192];
    loop {
        let count = input.read(&mut block).await?;
        if count == 0 {
            break;
        }
        for part in block[..count].split_inclusive(|b| *b == b'\n') {
            if line.len() + part.len() > 128 * 1024 {
                output.append(&line);
                line.clear();
            }
            line.extend_from_slice(part);
            if line.last() == Some(&b'\n') {
                output.record(&line, test, stdout);
                line.clear();
            }
        }
    }
    if !line.is_empty() {
        output.record(&line, test, stdout);
    }
    Ok(output)
}

pub(crate) async fn run(test: &Test, cancel: CancellationToken) -> io::Result<Report> {
    let started = Instant::now();
    if test.format == Format::RustDoc {
        let mut selection = test.clone();
        selection.format = Format::RustDocList;
        selection.arguments.push("--list".into());
        let mut listing = execute(&selection, cancel.clone(), started).await?;
        if listing.outcome != Outcome::Passed {
            return Ok(listing);
        }
        let Some(skips) =
            super::rustdoc::exclude_other_cases(&listing.output, &test.file, &test.name)
        else {
            listing.outcome = Outcome::NoMatch;
            return Ok(listing);
        };
        let mut target = test.clone();
        for skip in skips {
            target.arguments.extend(["--skip".into(), skip]);
        }
        return execute(&target, cancel, started).await;
    }
    execute(test, cancel, started).await
}

async fn execute(test: &Test, cancel: CancellationToken, started: Instant) -> io::Result<Report> {
    let report_file = matches!(test.format, Format::Junit | Format::JestJson)
        .then(tempfile::tempdir)
        .transpose()?;
    let report_path = report_file.as_ref().map(|dir| dir.path().join("result"));
    let path = std::path::Path::new(&test.program);
    let explicit = path.is_absolute().then_some(test.program.as_str());
    let binary = discovery::discover(&test.program, &[], Some(&test.program), &[], explicit)
        .ok_or(io::ErrorKind::NotFound)?;
    let mut command = CommandWrap::with_new(binary.program, |cmd| {
        cmd.current_dir(&test.directory)
            .args(&binary.arguments)
            .args(&test.arguments)
            .envs(&test.environment)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(path) = &report_path {
            cmd.arg(if test.format == Format::Junit {
                "--log-junit"
            } else {
                "--outputFile"
            })
            .arg(path);
        }
    });
    command.wrap(KillOnDrop);
    #[cfg(unix)]
    command.wrap(process_wrap::tokio::ProcessGroup::leader());
    #[cfg(windows)]
    command.wrap(process_wrap::tokio::JobObject);
    if cancel.is_cancelled() {
        return Err(io::ErrorKind::Interrupted.into());
    }
    let mut child = command.spawn()?;
    let stdout = child.stdout().take().ok_or(io::ErrorKind::BrokenPipe)?;
    let stderr = child.stderr().take().ok_or(io::ErrorKind::BrokenPipe)?;
    let work = async {
        tokio::try_join!(
            child.wait(),
            capture(stdout, test, true),
            capture(stderr, test, false)
        )
    };
    let (status, mut stdout, mut stderr) = tokio::select! {
        biased;
        () = cancel.cancelled() => {
            Box::into_pin(child.kill()).await?;
            return Ok(Report { outcome: Outcome::Stopped, elapsed: started.elapsed(), output: String::new(), failure: None });
        },
        result = work => result?,
    };
    if let Some(path) = report_path
        && status.success()
    {
        let file = tokio::fs::File::open(path).await?;
        let bytes = crate::infrastructure::process::bounded(file, 16 * 1024 * 1024)
            .await
            .map_err(|_| io::ErrorKind::InvalidData)?;
        stdout.passed = match test.format {
            Format::Junit => std::str::from_utf8(&bytes)
                .ok()
                .and_then(|xml| roxmltree::Document::parse(xml).ok())
                .is_some_and(|doc| {
                    doc.descendants().any(|node| {
                        node.has_tag_name("testcase")
                            && node.attribute("name").is_some_and(|n| {
                                n == test.name
                                    || n.strip_prefix(&test.name)
                                        .is_some_and(|rest| rest.starts_with(" with data set "))
                            })
                            && !node.children().any(|n| {
                                n.has_tag_name("failure")
                                    || n.has_tag_name("error")
                                    || n.has_tag_name("skipped")
                            })
                    })
                }),
            Format::JestJson => serde_json::from_slice::<serde_json::Value>(&bytes)?
                .get("testResults")
                .and_then(|v| v.as_array())
                .into_iter()
                .flatten()
                .any(|file| {
                    file["assertionResults"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .any(|r| r["title"] == test.name && r["status"] == "passed")
                }),
            _ => false,
        }
    }
    let outcome = if !status.success() {
        Outcome::Failed
    } else if stdout.passed
        || test.is_executable()
        || (test.format == Format::RustDocList && !stdout.truncated)
    {
        Outcome::Passed
    } else {
        Outcome::NoMatch
    };
    let mut output = if test.format == Format::RustDocList && outcome == Outcome::Passed {
        String::new()
    } else {
        String::from_utf8_lossy(stderr.tail.make_contiguous()).into_owned()
    };
    output.push_str(&String::from_utf8_lossy(stdout.tail.make_contiguous()));
    Ok(Report {
        outcome,
        elapsed: started.elapsed(),
        output,
        failure: stdout.failure.or(stderr.failure),
    })
}
