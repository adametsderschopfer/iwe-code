//! Execute the selected launch configuration using its project tools.

use super::{Launch, config::expand_path};
use crate::{
    domain::debugger::ProjectAction,
    infrastructure::language_server::run_tests::{self, Report, Test},
};
use std::{io, path::Path};
use tokio_util::sync::CancellationToken;

pub(crate) async fn run_project(
    launch: Launch,
    action: ProjectAction,
    cancel: CancellationToken,
) -> io::Result<Report> {
    let config = &launch.config;
    let pack = launch.adapter.commands.as_ref();
    let command = match action {
        ProjectAction::Run if config.listen => None,
        ProjectAction::Run => config.run_command.as_ref().or_else(|| {
            let modes = &pack?.run;
            modes
                .get(config.mode.as_deref().unwrap_or("default"))
                .or_else(|| modes.get("default"))
        }),
        ProjectAction::Build => config.build_command.as_ref().or_else(|| Some(&pack?.build)),
    }
    .filter(|args| !args.is_empty())
    .ok_or(io::ErrorKind::InvalidInput)?;
    let expand = |path: &Path| expand_path(&launch.root, &launch.file, path);
    let directory = expand(&config.cwd)?;
    let program = expand(&config.program)?;
    let utf8 = |s: &Path| {
        s.to_str()
            .map(str::to_owned)
            .ok_or(io::ErrorKind::InvalidInput)
    };
    let mut expanded = Vec::new();
    for arg in command {
        match arg.as_str() {
            "${args}" => expanded.extend(config.args.iter().cloned()),
            "${runtimeArgs}" => expanded.extend(config.runtime_args.iter().cloned()),
            "${buildFlags}" => expanded.extend(launch.adapter.build_flags.iter().cloned()),
            "${runtime}" => {
                let runtime = config
                    .runtime_executable
                    .as_deref()
                    .or_else(|| pack?.runtime.as_deref().map(Path::new))
                    .ok_or(io::ErrorKind::InvalidInput)?;
                expanded.push(if runtime.components().count() > 1 {
                    utf8(&expand(runtime)?)?
                } else {
                    utf8(runtime)?
                });
            }
            other => expanded.push(
                other
                    .replace("${workspaceFolder}", &utf8(&launch.root)?)
                    .replace("${file}", &utf8(&launch.file)?)
                    .replace("${program}", &utf8(&program)?),
            ),
        }
    }
    let mut args = expanded.into_iter();
    let executable = args
        .next()
        .filter(|arg| !arg.is_empty())
        .ok_or(io::ErrorKind::InvalidInput)?;
    let path = Path::new(&executable);
    let executable = if !path.is_absolute() && path.components().count() > 1 {
        utf8(&directory.join(path))?
    } else {
        executable
    };
    let task = Test::executable(
        config.name.clone(),
        launch.file,
        launch.root,
        directory,
        executable,
        args.collect(),
        config.env.clone(),
    );
    let mut report = run_tests::run(&task, cancel).await?;
    let mut values: Vec<_> = config.env.values().filter(|s| !s.is_empty()).collect();
    values.sort_by_key(|s| std::cmp::Reverse(s.len()));
    for value in values {
        report.output = report.output.replace(value.as_str(), "•••");
    }
    Ok(report)
}
