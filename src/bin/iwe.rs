//! Keep existing scripts and file associations working after the QIWE rename.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::{
    io,
    process::{Command, ExitCode},
};

fn forward() -> io::Result<ExitCode> {
    let executable =
        std::env::current_exe()?.with_file_name(if cfg!(windows) { "qiwe.exe" } else { "qiwe" });
    let mut command = Command::new(executable);
    command.args(std::env::args_os().skip(1));
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        Err(command.exec())
    }
    #[cfg(not(unix))]
    {
        Ok(command
            .status()?
            .code()
            .and_then(|code| u8::try_from(code).ok())
            .map_or(ExitCode::FAILURE, ExitCode::from))
    }
}

fn main() -> ExitCode {
    forward().unwrap_or_else(|error| {
        eprintln!("qiwe: {error}");
        ExitCode::FAILURE
    })
}
