//! Read reference lines once per file. Open drafts take precedence over files on disk.

use crate::domain::language::{Position, Range as SourceRange, byte_offset};
use std::{
    collections::{BTreeMap, HashMap},
    io::{BufRead, BufReader, Cursor, Read},
    ops::Range,
    path::{Path, PathBuf},
    sync::Arc,
};

#[cfg(test)]
mod tests;

#[derive(Debug, Clone)]
pub(crate) struct Excerpt {
    pub text: String,
    pub highlight: Range<usize>,
}

fn excerpt(line: &str, range: SourceRange) -> Option<Excerpt> {
    let byte = |character| byte_offset(line, Position { line: 0, character });
    let start = byte(range.start.character)?;
    let end = if range.end.line == range.start.line {
        byte(range.end.character)?
    } else {
        line.len()
    };
    let selected = line.get(start..end)?;
    let before = line[..start].trim_start();
    let after = line[end..].trim_end();
    let left = before.char_indices().rev().nth(71).map_or(0, |(i, _)| i);
    let right = after
        .char_indices()
        .nth(120)
        .map_or(after.len(), |(i, _)| i);
    let mut text = String::new();
    if left > 0 {
        text.push('…');
    }
    text.push_str(&before[left..]);
    let start = text.len();
    text.extend(selected.chars().take(120));
    let highlight = start..text.len();
    text.push_str(&after[..right]);
    if right < after.len() {
        text.push('…');
    }
    Some(Excerpt { text, highlight })
}

pub(crate) fn read(
    locations: Vec<(PathBuf, SourceRange)>,
    drafts: Vec<(PathBuf, Arc<String>)>,
    cancel: &tokio_util::sync::CancellationToken,
) -> std::io::Result<Vec<Option<Excerpt>>> {
    let mut results = vec![None; locations.len()];
    let drafts: HashMap<_, _> = drafts.into_iter().collect();
    let mut files = BTreeMap::<&Path, Vec<usize>>::new();
    for (index, (path, _)) in locations.iter().enumerate() {
        files.entry(path).or_default().push(index);
    }
    for (path, mut positions) in files {
        if cancel.is_cancelled() {
            return Err(std::io::ErrorKind::Interrupted.into());
        }
        let mut reader: Box<dyn BufRead> = if let Some(draft) = drafts.get(path) {
            Box::new(Cursor::new(draft.as_bytes()))
        } else if std::fs::metadata(path).is_ok_and(|metadata| metadata.is_file())
            && let Ok(file) = std::fs::File::open(path)
        {
            Box::new(BufReader::new(file.take(super::MAX_MESSAGE_BYTES as u64)))
        } else {
            continue;
        };
        positions.sort_unstable_by_key(|index| locations[*index].1.start.line);
        let mut next_line = 0_u64;
        let mut line = String::new();
        for index in positions {
            let range = locations[index].1;
            let target = range.start.line;
            while next_line <= u64::from(target) {
                if cancel.is_cancelled() {
                    return Err(std::io::ErrorKind::Interrupted.into());
                }
                line.clear();
                if !matches!(reader.read_line(&mut line), Ok(n) if n > 0) {
                    break;
                }
                next_line += 1;
            }
            if next_line <= u64::from(target) {
                break;
            }
            results[index] = excerpt(line.trim_end_matches(['\r', '\n']), range);
        }
    }
    Ok(results)
}
