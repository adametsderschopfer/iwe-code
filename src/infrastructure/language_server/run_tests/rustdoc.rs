//! Restrict Rustdoc's whitespace-split harness filters to the chosen file and documentation block.
use std::path::Path;

pub(super) fn exclude_other_cases(list: &str, file: &Path, name: &str) -> Option<Vec<String>> {
    let cases: Vec<_> = list
        .lines()
        .filter_map(|s| s.strip_suffix(": test"))
        .collect();
    let mut matches = cases.iter().copied().filter(|case| {
        let Some((path, item)) = case.rsplit_once(" - ") else {
            return false;
        };
        item == name && file.ends_with(path)
    });
    let target = matches.next()?;
    if matches.next().is_some() {
        return None;
    }
    let mut skips = Vec::<String>::new();
    for other in cases.into_iter().filter(|c| *c != target) {
        if skips.iter().any(|s| other.contains(s)) {
            continue;
        }
        let unique = other
            .split_whitespace()
            .find(|part| !part.starts_with('-') && !target.contains(part))?;
        skips.push(unique.to_owned());
    }
    Some(skips)
}
