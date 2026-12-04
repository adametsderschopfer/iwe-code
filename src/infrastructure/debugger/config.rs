//! Read project launch settings and expand local paths on explicit debugger actions.
use crate::domain::debugger::{Adapter, Configuration};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    io,
    path::{Path, PathBuf},
};

#[derive(Deserialize)]
struct File {
    configurations: Vec<Configuration>,
}

pub(crate) const CONFIG_PATH: &str = ".qiwe/launch.json";

pub(crate) async fn configurations(root: &Path, adapter: &str) -> io::Result<Vec<Configuration>> {
    let file = tokio::fs::File::open(root.join(CONFIG_PATH)).await?;
    let bytes = crate::infrastructure::process::bounded(file, 256 * 1024)
        .await
        .map_err(|_| io::ErrorKind::InvalidData)?;
    let configs: File = serde_json::from_slice(&bytes)?;
    let matching = configs
        .configurations
        .into_iter()
        .filter(|c| c.adapter == adapter)
        .collect::<Vec<_>>();
    if matching.is_empty()
        || matching.len() > 128
        || matching
            .iter()
            .any(|c| c.name.trim().is_empty() || (c.program.as_os_str().is_empty() && !c.listen))
    {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok(matching)
}

pub(super) fn expand_path(root: &Path, source: &Path, p: &Path) -> io::Result<PathBuf> {
    let val = p.to_str().ok_or(io::ErrorKind::InvalidInput)?;
    let val = val
        .replace(
            "${workspaceFolder}",
            root.to_str().ok_or(io::ErrorKind::InvalidInput)?,
        )
        .replace(
            "${file}",
            source.to_str().ok_or(io::ErrorKind::InvalidInput)?,
        );
    if val.contains("${") {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    #[cfg(windows)]
    let val = val.replace('/', std::path::MAIN_SEPARATOR_STR);
    Ok(root.join(val))
}

pub(super) fn launch_arguments(
    root: &Path,
    source: &Path,
    config: &Configuration,
    adapter: &Adapter,
) -> io::Result<Value> {
    let expand = |p: &Path| expand_path(root, source, p);
    let mut args = Value::Object(adapter.launch_defaults.clone());
    if config.listen {
        if !adapter.supports_listen
            || !config.program.as_os_str().is_empty()
            || !config.args.is_empty()
            || !config.env.is_empty()
            || !config.runtime_args.is_empty()
            || config.runtime_executable.is_some()
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let port = config
            .port
            .filter(|p| *p != 0)
            .ok_or(io::ErrorKind::InvalidInput)?;
        args["port"] = json!(port);
        let fields = args.as_object_mut().ok_or(io::ErrorKind::InvalidData)?;
        fields.remove("runtimeArgs");
        fields.remove("env");
    } else {
        args["program"] = json!(expand(&config.program)?);
        args["cwd"] = json!(expand(&config.cwd)?);
        args["args"] = json!(config.args);
        let mut env = args["env"].as_object().cloned().unwrap_or_default();
        env.extend(config.env.iter().map(|(k, v)| (k.clone(), json!(v))));
        args["env"] = Value::Object(env);
        if let Some(port) = config.port {
            args["port"] = json!(port);
        }
        if let Some(executable) = &config.runtime_executable {
            args["runtimeExecutable"] = json!(executable);
        }
        if !config.runtime_args.is_empty() {
            let mut runtime_args = config
                .runtime_args
                .iter()
                .map(|s| json!(s))
                .collect::<Vec<_>>();
            if let Some(defaults) = args["runtimeArgs"].as_array() {
                runtime_args.extend(defaults.iter().cloned());
            }
            args["runtimeArgs"] = Value::Array(runtime_args);
        }
        if let Some(mode) = &config.mode {
            args["mode"] = json!(mode);
        }
    }
    if !config.path_mappings.is_empty() {
        let mut paths = serde_json::Map::new();
        for (remote, local) in &config.path_mappings {
            paths.insert(remote.clone(), json!(expand(local)?));
        }
        args["pathMappings"] = Value::Object(paths);
    }
    args["name"] = json!(config.name);
    args["type"] = json!(config.adapter);
    args["request"] = json!("launch");
    if !config.out_files.is_empty() {
        args["outFiles"] = json!(
            config
                .out_files
                .iter()
                .map(|p| expand(p))
                .collect::<io::Result<Vec<_>>>()?
        );
    }
    if let Some(defaults) = args.as_object_mut() {
        for name in adapter.launch_defaults.keys() {
            if let Some(value) = defaults.get_mut(name) {
                expand_defaults(value, root, &expand(&config.program)?);
            }
        }
    }
    Ok(args)
}

fn expand_defaults(value: &mut Value, root: &Path, program: &Path) {
    match value {
        Value::String(text) if text == "${workspaceFolder}" => *value = json!(root),
        Value::String(text) if text == "${program}" => *value = json!(program),
        Value::Array(items) => {
            for item in items {
                expand_defaults(item, root, program);
            }
        }
        _ => {}
    }
}

/// Create an example only when the user opens launch settings for the first time.
pub(crate) async fn prepare_configuration_file(
    root: &Path,
    adapter: &Adapter,
) -> io::Result<PathBuf> {
    use std::io::Write;
    let path = root.join(CONFIG_PATH);
    let root = root.to_owned();
    let example = json!({"configurations":[{"name":root.file_name().unwrap_or_default().to_string_lossy(),"type":adapter.id,"program":adapter.example_program,"cwd":".","args":[],"env":{}}]});
    tokio::task::spawn_blocking(move || {
        let directory = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
        std::fs::create_dir_all(directory)?;
        if !dunce::canonicalize(directory)?.starts_with(dunce::canonicalize(&root)?) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        if !path.exists() {
            let mut temp = tempfile::NamedTempFile::new_in(directory)?;
            serde_json::to_writer_pretty(temp.as_file_mut(), &example)?;
            temp.write_all(b"\n")?;
            match temp.persist_noclobber(&path) {
                Ok(_) => {}
                Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e.error),
            }
        }
        Ok(path)
    })
    .await
    .map_err(io::Error::other)?
}
