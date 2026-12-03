//! Select indentation from the file language and the source surrounding a line break.

use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Syntax {
    Text,
    Braces,
    Script,
    Rust,
    Go,
    Css,
    Markup,
    Python,
    Sass,
    Stylus,
}

impl Syntax {
    pub(crate) fn for_path(path: &Path) -> Self {
        match path
            .extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str()
        {
            "css" | "pcss" | "postcss" => Self::Css,
            "js" | "mjs" | "cjs" | "ts" | "mts" | "cts" => Self::Script,
            "rs" => Self::Rust,
            "go" => Self::Go,
            "scss" | "less" | "java" | "kt" | "c" | "cpp" | "h" | "cs" | "swift" | "json"
            | "jsonc" | "php" => Self::Braces,
            "html" | "htm" | "xml" | "svg" | "astro" | "vue" | "svelte" | "jsx" | "tsx" => {
                Self::Markup
            }
            "py" | "pyi" => Self::Python,
            "sass" => Self::Sass,
            "styl" | "stylus" => Self::Stylus,
            _ => Self::Text,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Indentation {
    pub tabs: bool,
    pub width: usize,
    pub tab_width: usize,
}

impl Indentation {
    pub(crate) fn for_path(path: &Path) -> Self {
        let go = path.extension().is_some_and(|ext| ext == "go");
        let width = match path.extension().and_then(|extension| extension.to_str()) {
            Some(
                "css" | "scss" | "sass" | "less" | "styl" | "stylus" | "pcss" | "postcss" | "js"
                | "mjs" | "cjs" | "ts" | "mts" | "cts" | "tsx" | "jsx" | "html" | "htm" | "vue"
                | "astro" | "svelte" | "json" | "jsonc",
            ) => 2,
            _ if go => 8,
            _ => 4,
        };
        Self {
            tabs: go,
            width,
            tab_width: width,
        }
    }

    pub(crate) fn unit(self, leading: &str) -> String {
        if !self.tabs {
            return " ".repeat(self.width);
        }
        let column = leading
            .chars()
            .fold(0, |column, character| match character {
                '\t' => column + self.tab_width - column % self.tab_width,
                _ => column + 1,
            });
        let end = column + self.width;
        let tabs = end / self.tab_width - column / self.tab_width;
        if tabs == 0 {
            " ".repeat(self.width)
        } else {
            format!("{}{}", "\t".repeat(tabs), " ".repeat(end % self.tab_width))
        }
    }
}

pub(crate) struct Newline {
    pub insertion: String,
    pub column: usize,
    pub trim_right: usize,
}

/// `before` ends at the first selected byte. `right` starts after the last selected byte.
pub(crate) fn newline(
    before: &str,
    right: &str,
    ending: &str,
    syntax: Syntax,
    settings: Indentation,
) -> Newline {
    let line = before.rsplit(['\r', '\n']).next().unwrap_or("");
    let base = &line[..line.len() - line.trim_start_matches([' ', '\t']).len()];
    let code = line.trim();
    let rest = right.trim_start_matches([' ', '\t']);
    let marker = block_marker(code, rest, syntax).filter(|_| in_code(before, syntax));
    let opens = marker.is_some() || opens_before_comment(before, line, syntax);
    let mut insertion = format!("{ending}{base}");
    if opens {
        insertion.push_str(&settings.unit(base));
    }
    let column = insertion.len() - ending.len();
    let split = opens && marker == Some(true);
    if split {
        insertion.push_str(ending);
        insertion.push_str(base);
    }
    Newline {
        insertion,
        column,
        trim_right: if split { right.len() - rest.len() } else { 0 },
    }
}

/// A trailing comment can explain the opening construct on the same line.
fn opens_before_comment(text: &str, line: &str, syntax: Syntax) -> bool {
    let delimiter = match syntax {
        Syntax::Python => "#",
        Syntax::Text | Syntax::Css => return false,
        _ => "//",
    };
    line.match_indices(delimiter).any(|(index, _)| {
        block_marker(line[..index].trim(), "", syntax).is_some()
            && in_code(&text[..text.len() - line.len() + index], syntax)
    })
}

/// Return whether an opening construct also has its matching close on the right.
fn block_marker(left: &str, right: &str, syntax: Syntax) -> Option<bool> {
    if syntax == Syntax::Text || left.is_empty() {
        return None;
    }
    let closing = match left.as_bytes().last()? {
        b'{' => Some('}'),
        b'[' => Some(']'),
        b'(' => Some(')'),
        _ => None,
    };
    if let Some(closing) = closing {
        return Some(right.starts_with(closing));
    }
    match syntax {
        Syntax::Markup if left.ends_with('}') => {
            let (_, block) = left.rsplit_once("{#").or_else(|| left.rsplit_once("{:"))?;
            let directive = block
                .split(|c: char| c == '}' || c.is_whitespace())
                .next()?;
            let owner = match directive {
                "if" | "else" => "if",
                "each" => "each",
                "await" | "then" | "catch" => "await",
                "key" => "key",
                "snippet" => "snippet",
                _ => return None,
            };
            Some(
                right
                    .strip_prefix("{/")
                    .and_then(|tail| tail.strip_prefix(owner))
                    .is_some_and(|tail| tail.starts_with('}')),
            )
        }
        Syntax::Markup if left.ends_with('>') && !left.ends_with("/>") => {
            let (before, tag) = left.rsplit_once('<')?;
            if before.ends_with(|c: char| c.is_alphanumeric() || c == '_') {
                return None;
            }
            if tag == ">" {
                return Some(right.starts_with("</>"));
            }
            let end = tag.find(|c: char| c.is_whitespace() || c == '>')?;
            let name = &tag[..end];
            if !name.starts_with(|c: char| c.is_alphabetic())
                || [
                    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta",
                    "param", "source", "track", "wbr",
                ]
                .contains(&name)
            {
                return None;
            }
            let matches = right
                .strip_prefix("</")
                .and_then(|value| value.strip_prefix(name))
                .is_some_and(|tail| tail.trim_start().starts_with('>'));
            Some(matches)
        }
        Syntax::Python if left.ends_with(':') => {
            let first = left
                .split(|c: char| c.is_whitespace() || c == ':' || c == '(')
                .next()?;
            matches!(
                first,
                "if" | "elif"
                    | "else"
                    | "for"
                    | "while"
                    | "with"
                    | "try"
                    | "except"
                    | "finally"
                    | "def"
                    | "class"
                    | "match"
                    | "case"
                    | "async"
            )
            .then_some(false)
        }
        Syntax::Sass | Syntax::Stylus => style_block(left, syntax).then_some(false),
        _ => None,
    }
}

fn style_block(line: &str, syntax: Syntax) -> bool {
    if syntax == Syntax::Sass && line.starts_with('=') {
        return true;
    }
    if line.starts_with(['$', '/']) || line.contains('=') {
        return false;
    }
    if line.starts_with('@') {
        return [
            "@media",
            "@supports",
            "@layer",
            "@container",
            "@mixin",
            "@function",
            "@if",
            "@else",
            "@each",
            "@for",
            "@while",
            "@keyframes",
            "@font-face",
        ]
        .iter()
        .any(|keyword| line.split_whitespace().next() == Some(keyword));
    }
    if line.starts_with(['.', '#', '&', ':', '[', '+', '~', '>']) {
        return true;
    }
    if line.contains(':')
        && (line.contains(": ")
            || !line.contains(char::is_whitespace)
                && !line.ends_with(':')
                && line.split_once(':').is_some_and(|(_, value)| {
                    value.starts_with(['#', '$']) || value.starts_with(|c: char| c.is_ascii_digit())
                }))
    {
        return false;
    }
    // Stylus permits declarations without a colon. A lone tag still starts a nested rule.
    syntax == Syntax::Sass || !line.contains(char::is_whitespace)
}

fn in_code(text: &str, syntax: Syntax) -> bool {
    let bytes = text.as_bytes();
    let mut index = 0;
    let mut quote = 0;
    let mut triple = false;
    let mut block_end: &[u8] = b"";
    let mut comment = false;
    let mut interpolations = Vec::<usize>::new();
    let mut block_depth = 0;
    while index < bytes.len() {
        let rest = &bytes[index..];
        let byte = rest[0];
        if comment {
            comment = !matches!(byte, b'\r' | b'\n');
        } else if !block_end.is_empty() {
            if syntax == Syntax::Rust && rest.starts_with(b"/*") {
                block_depth += 1;
                index += 2;
                continue;
            }
            if rest.starts_with(block_end) {
                index += block_end.len();
                if block_depth == 0 {
                    block_end = b"";
                } else {
                    block_depth -= 1;
                }
                continue;
            }
        } else if quote != 0 {
            if quote == b'`'
                && matches!(syntax, Syntax::Script | Syntax::Markup)
                && rest.starts_with(b"${")
            {
                quote = 0;
                interpolations.push(1);
                index += 2;
                continue;
            }
            if byte == b'\\' && !(syntax == Syntax::Go && quote == b'`') {
                index += 2;
                continue;
            }
            if byte == quote && (!triple || rest.starts_with(&[quote; 3])) {
                index += if triple { 3 } else { 1 };
                quote = 0;
                continue;
            }
            if matches!(byte, b'\r' | b'\n') && !triple && quote != b'`' {
                quote = 0;
            }
        } else if syntax == Syntax::Markup && rest.starts_with(b"<!--") {
            block_end = b"-->";
            index += 4;
            continue;
        } else if syntax != Syntax::Python && rest.starts_with(b"/*") {
            block_end = b"*/";
            index += 2;
            continue;
        } else if (syntax == Syntax::Python && byte == b'#')
            || (!matches!(syntax, Syntax::Python | Syntax::Css) && rest.starts_with(b"//"))
        {
            comment = true;
        } else if let Some(depth) = interpolations.last_mut()
            && matches!(byte, b'{' | b'}')
        {
            if byte == b'{' {
                *depth += 1;
            } else {
                *depth -= 1;
                if *depth == 0 {
                    interpolations.pop();
                    quote = b'`';
                    triple = false;
                }
            }
        } else if matches!(byte, b'\'' | b'"' | b'`') {
            if syntax == Syntax::Rust
                && byte == b'\''
                && rest
                    .get(1)
                    .is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_')
                && rest.get(2) != Some(&b'\'')
            {
                index += 1;
                continue;
            }
            quote = byte;
            triple = syntax == Syntax::Python && rest.starts_with(&[quote; 3]);
            index += if triple { 3 } else { 1 };
            continue;
        }
        index += 1;
    }
    quote == 0 && !comment && block_end.is_empty()
}

#[cfg(test)]
mod tests;
