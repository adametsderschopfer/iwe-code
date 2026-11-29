//! Read the containers that belong to a selected Compose project.

use super::{Error, adapter, model::operand};
use std::{collections::BTreeMap, path::Path};

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct Member {
    #[serde(rename = "ID")]
    pub id: String,
    pub name: String,
    pub state: String,
    #[serde(default)]
    pub health: String,
    #[serde(default)]
    pub exit_code: i32,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Row {
    project: String,
    service: String,
    #[serde(flatten)]
    member: Member,
}

#[derive(Debug)]
pub(crate) struct Service {
    pub name: String,
    pub members: Vec<Member>,
}

pub(super) async fn load(context: &str, root: &Path, project: &str) -> Result<Vec<Service>, Error> {
    if !operand(project) {
        return Err(Error::Invalid);
    }
    let args = [
        "compose",
        "--project-name",
        project,
        "ps",
        "--all",
        "--format",
        "json",
    ]
    .map(String::from);
    let output = adapter::run(Some(context), &args, root, false, false).await?;
    parse(project, &output)
}

pub(super) fn parse(project: &str, output: &str) -> Result<Vec<Service>, Error> {
    let output = output.trim();
    let rows: Vec<Row> = if output.starts_with('[') {
        serde_json::from_str(output).map_err(|_| Error::Invalid)?
    } else {
        serde_json::Deserializer::from_str(output)
            .into_iter()
            .collect::<Result<_, _>>()
            .map_err(|_| Error::Invalid)?
    };
    let mut services = BTreeMap::<_, Vec<_>>::new();
    for row in rows {
        if row.project == project && operand(&row.service) && operand(&row.member.id) {
            services.entry(row.service).or_default().push(row.member);
        }
    }
    Ok(services
        .into_iter()
        .map(|(name, mut members)| {
            members.sort_unstable_by(|a, b| a.name.cmp(&b.name));
            Service { name, members }
        })
        .collect())
}

pub(super) fn log_args(project: &str, service: &str, member: Option<&Member>) -> Vec<String> {
    if let Some(member) = member {
        ["container", "logs", "--tail", "500", "--", &member.id]
            .map(String::from)
            .to_vec()
    } else {
        [
            "compose",
            "--project-name",
            project,
            "logs",
            "--no-color",
            "--tail",
            "500",
            "--",
            service,
        ]
        .map(String::from)
        .to_vec()
    }
}
