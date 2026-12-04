//! Decode the server's relative UTF-16 positions against the exact source snapshot.
use std::{collections::BTreeMap, ops::Range};

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub(crate) enum Role {
    Type,
    TypeParameter,
    Namespace,
    Function,
    Method,
    Field,
    Parameter,
    Variable,
    MutableVariable,
    Constant,
    Macro,
    Lifetime,
    Attribute,
}

impl Role {
    fn named(name: &str) -> Option<Self> {
        Some(match name {
            "class" | "type" | "struct" | "interface" | "enum" | "trait" | "builtinType"
            | "typeAlias" | "union" => Self::Type,
            "typeParameter" => Self::TypeParameter,
            "namespace" | "module" => Self::Namespace,
            "function" => Self::Function,
            // The TypeScript server calls instance methods "member" in its legend.
            "method" | "member" => Self::Method,
            "property" => Self::Field,
            "parameter" | "selfKeyword" => Self::Parameter,
            "variable" => Self::Variable,
            "enumMember" | "const" | "constant" | "static" => Self::Constant,
            "macro" | "procMacro" | "deriveMacro" => Self::Macro,
            "lifetime" => Self::Lifetime,
            "decorator" | "attribute" => Self::Attribute,
            _ => return None,
        })
    }
}

#[derive(Debug, Default)]
pub(crate) struct Tokens {
    roles: BTreeMap<usize, Vec<(Range<usize>, Role)>>,
    deprecated: BTreeMap<usize, Vec<Range<usize>>>,
}

impl Tokens {
    pub(crate) fn line(&self, row: usize) -> &[(Range<usize>, Role)] {
        self.roles.get(&row).map_or(&[], Vec::as_slice)
    }

    pub(crate) fn deprecated(&self, row: usize) -> &[Range<usize>] {
        self.deprecated.get(&row).map_or(&[], Vec::as_slice)
    }

    pub(crate) fn has_deprecations(&self) -> bool {
        !self.deprecated.is_empty()
    }

    /// Some servers supply declaration ranges through document symbols alone.
    pub(crate) fn declarations(text: &str, symbols: &serde_json::Value) -> Self {
        let lines: Vec<_> = text.split('\n').collect();
        let mut tokens = Self::default();
        let mut pending: Vec<_> = symbols.as_array().into_iter().flatten().collect();
        while let Some(symbol) = pending.pop() {
            pending.extend(symbol["children"].as_array().into_iter().flatten());
            let role = match symbol["kind"].as_u64() {
                Some(2..=4) => Role::Namespace,
                Some(5 | 10 | 11 | 23) => Role::Type,
                Some(6 | 9) => Role::Method,
                Some(7 | 8) => Role::Field,
                Some(12) => Role::Function,
                Some(13) => Role::Variable,
                Some(14 | 22) => Role::Constant,
                Some(26) => Role::TypeParameter,
                _ => continue,
            };
            let range = symbol
                .get("selectionRange")
                .unwrap_or(&symbol["location"]["range"]);
            let Ok(range) = serde_json::from_value::<super::Range>(range.clone()) else {
                continue;
            };
            let row = range.start.line as usize;
            let Some(line) = lines
                .get(row)
                .filter(|_| range.start.line == range.end.line)
            else {
                continue;
            };
            let (Some(start), Some(end)) = (
                utf16_prefix(line, range.start.character as usize),
                utf16_prefix(line, range.end.character as usize),
            ) else {
                continue;
            };
            // Flat SymbolInformation can select an entire statement.
            let Some(name) = symbol["name"].as_str() else {
                continue;
            };
            if line.get(start..end).is_some_and(|token| {
                !token.is_empty() && token.trim_start_matches('$') == name.trim_start_matches('$')
            }) {
                tokens
                    .roles
                    .entry(row)
                    .or_default()
                    .push((start..end, role));
                if symbol["deprecated"] == true
                    || symbol["tags"]
                        .as_array()
                        .is_some_and(|tags| tags.iter().any(|tag| tag == 1))
                {
                    tokens.deprecated.entry(row).or_default().push(start..end);
                }
            }
        }
        for line in tokens.roles.values_mut() {
            line.sort_by_key(|(range, _)| (range.start, range.end));
            line.dedup_by(|a, b| a.0 == b.0);
        }
        for line in tokens.deprecated.values_mut() {
            line.sort_by_key(|range| (range.start, range.end));
            line.dedup();
        }
        tokens
    }

    pub(crate) fn decode(
        text: &str,
        types: &[String],
        modifiers: &[String],
        data: &[u32],
    ) -> Option<Self> {
        let groups = data.chunks_exact(5);
        if !groups.remainder().is_empty() {
            return None;
        }
        let roles: Vec<_> = types.iter().map(|name| Role::named(name)).collect();
        let mask = |name: &str| {
            modifiers
                .iter()
                .position(|modifier| modifier == name)
                .and_then(|bit| 1u32.checked_shl(bit as u32))
                .unwrap_or(0)
        };
        let deprecated = mask("deprecated");
        let mutable = mask("mutable");
        let readonly = mask("readonly");
        let mut rows = text.split('\n');
        let mut remaining = rows.next()?.trim_end_matches('\r');
        let (mut row, mut previous_column, mut end_column, mut end_byte) =
            (0usize, 0usize, 0usize, 0usize);
        let mut tokens = Self::default();
        for entry in groups {
            let skip = entry[0] as usize;
            if skip > 0 {
                remaining = rows.nth(skip - 1)?.trim_end_matches('\r');
                row = row.checked_add(skip)?;
                previous_column = 0;
                end_column = 0;
                end_byte = 0;
            }
            let column = previous_column.checked_add(entry[1] as usize)?;
            let length = entry[2] as usize;
            let gap = utf16_prefix(remaining, column.checked_sub(end_column)?)?;
            remaining = &remaining[gap..];
            let start = end_byte + gap;
            let width = utf16_prefix(remaining, length)?;
            end_byte = start + width;
            remaining = &remaining[width..];
            if let Some(role) = *roles.get(entry[3] as usize)?
                && width > 0
            {
                let role = match role {
                    Role::Variable if entry[4] & mutable != 0 => Role::MutableVariable,
                    Role::Variable if entry[4] & readonly != 0 => Role::Constant,
                    role => role,
                };
                tokens
                    .roles
                    .entry(row)
                    .or_default()
                    .push((start..end_byte, role));
            }
            if width > 0 && entry[4] & deprecated != 0 {
                tokens
                    .deprecated
                    .entry(row)
                    .or_default()
                    .push(start..end_byte);
            }
            previous_column = column;
            end_column = column.checked_add(length)?;
        }
        Some(tokens)
    }
}

fn utf16_prefix(text: &str, units: usize) -> Option<usize> {
    let mut left = units;
    let mut bytes = 0;
    let mut chars = text.chars();
    while left != 0 {
        let c = chars.next()?;
        left = left.checked_sub(c.len_utf16())?;
        bytes += c.len_utf8();
    }
    Some(bytes)
}

#[cfg(test)]
mod tests;
