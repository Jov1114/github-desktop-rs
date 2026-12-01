use egui::Color32;

use crate::theme::hex;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    Plain,
    Keyword,
    StringLit,
    Comment,
    Number,
    TypeName,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyntaxLang {
    Rust,
    JsTs,
    Python,
    CLike,
    Json,
    YamlToml,
    Shell,
    Css,
    Sql,
    Plain,
}

impl SyntaxLang {
    pub fn from_path(path: &str) -> Self {
        let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
        match ext.as_str() {
            "rs" => Self::Rust,
            "js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs" => Self::JsTs,
            "py" => Self::Python,
            "c" | "h" | "cpp" | "cc" | "hpp" | "cs" | "java" | "go" | "swift" | "kt" => Self::CLike,
            "json" | "jsonc" => Self::Json,
            "yml" | "yaml" | "toml" => Self::YamlToml,
            "sh" | "bash" | "zsh" => Self::Shell,
            "css" | "scss" | "less" => Self::Css,
            "sql" => Self::Sql,
            _ => Self::Plain,
        }
    }
}

pub fn token_color(kind: TokenKind, is_dark: bool, fallback: Color32) -> Color32 {
    match (kind, is_dark) {
        (TokenKind::Plain, _) => fallback,
        (TokenKind::Keyword, true) => hex(0xff7b72),
        (TokenKind::Keyword, false) => hex(0xd73a49),
        (TokenKind::StringLit, true) => hex(0xa5d6ff),
        (TokenKind::StringLit, false) => hex(0x032f62),
        (TokenKind::Comment, true) => hex(0x8b949e),
        (TokenKind::Comment, false) => hex(0x6a737d),
        (TokenKind::Number, true) => hex(0x79c0ff),
        (TokenKind::Number, false) => hex(0x005cc5),
        (TokenKind::TypeName, true) => hex(0xffa657),
        (TokenKind::TypeName, false) => hex(0x6f42c1),
    }
}

pub fn tokenize_line(line: &str, lang: SyntaxLang) -> Vec<(usize, usize, TokenKind)> {
    if lang == SyntaxLang::Plain || line.is_empty() {
        return vec![(0, line.len(), TokenKind::Plain)];
    }

    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut out = Vec::new();
    let mut i = 0;

    let hash_comment = matches!(lang, SyntaxLang::Python | SyntaxLang::YamlToml | SyntaxLang::Shell);
    let slash_comment = matches!(lang, SyntaxLang::Rust | SyntaxLang::JsTs | SyntaxLang::CLike | SyntaxLang::Css | SyntaxLang::Json);
    let dash_comment = lang == SyntaxLang::Sql;

    while i < len {
        let b = bytes[i];

        if (slash_comment && b == b'/' && i + 1 < len && bytes[i + 1] == b'/')
            || (hash_comment && b == b'#')
            || (dash_comment && b == b'-' && i + 1 < len && bytes[i + 1] == b'-')
        {
            out.push((i, len, TokenKind::Comment));
            break;
        }

        if b == b'"' || b == b'\'' || (lang == SyntaxLang::JsTs && b == b'`') {
            let quote = b;
            let start = i;
            i += 1;
            while i < len {
                if bytes[i] == b'\\' && i + 1 < len {
                    i += 2;
                    continue;
                }
                if bytes[i] == quote {
                    i += 1;
                    break;
                }
                i += 1;
            }
            out.push((start, i, TokenKind::StringLit));
            continue;
        }

        if b.is_ascii_digit() {
            let start = i;
            i += 1;
            while i < len
                && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'.')
            {
                i += 1;
            }
            out.push((start, i, TokenKind::Number));
            continue;
        }

        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            i += 1;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let word = &line[start..i];
            let kind = if is_keyword(word, lang) {
                TokenKind::Keyword
            } else if word.chars().next().is_some_and(|c| c.is_ascii_uppercase())
                && word.chars().any(|c| c.is_ascii_lowercase())
            {
                TokenKind::TypeName
            } else {
                TokenKind::Plain
            };
            out.push((start, i, kind));
            continue;
        }

        let start = i;
        // Advance one UTF-8 character safely.
        let ch_len = line[i..].chars().next().map_or(1, char::len_utf8);
        i += ch_len;
        if let Some(last) = out.last_mut()
            && last.2 == TokenKind::Plain
            && last.1 == start
        {
            last.1 = i;
        } else {
            out.push((start, i, TokenKind::Plain));
        }
    }

    out
}

fn is_keyword(word: &str, lang: SyntaxLang) -> bool {
    match lang {
        SyntaxLang::Rust => matches!(
            word,
            "fn" | "let" | "mut" | "pub" | "struct" | "enum" | "impl" | "trait" | "use" | "mod"
                | "if" | "else" | "match" | "for" | "while" | "loop" | "return" | "break"
                | "continue" | "const" | "static" | "type" | "where" | "async" | "await"
                | "self" | "Self" | "true" | "false" | "ref" | "move" | "unsafe" | "in" | "as"
        ),
        SyntaxLang::JsTs => matches!(
            word,
            "function" | "const" | "let" | "var" | "return" | "if" | "else" | "for" | "while"
                | "switch" | "case" | "break" | "continue" | "import" | "export" | "from"
                | "default" | "class" | "extends" | "interface" | "type" | "async" | "await"
                | "try" | "catch" | "finally" | "throw" | "new" | "this" | "true" | "false"
                | "null" | "undefined" | "typeof" | "readonly" | "private" | "public"
        ),
        SyntaxLang::Python => matches!(
            word,
            "def" | "class" | "return" | "if" | "elif" | "else" | "for" | "while" | "in" | "not"
                | "and" | "or" | "import" | "from" | "as" | "try" | "except" | "finally" | "with"
                | "yield" | "async" | "await" | "pass" | "break" | "continue" | "lambda"
                | "True" | "False" | "None" | "raise" | "assert"
        ),
        SyntaxLang::CLike => matches!(
            word,
            "if" | "else" | "for" | "while" | "switch" | "case" | "return" | "break" | "continue"
                | "class" | "struct" | "enum" | "interface" | "public" | "private" | "protected"
                | "static" | "const" | "void" | "var" | "func" | "package" | "import" | "new"
                | "try" | "catch" | "finally" | "throw" | "async" | "await" | "true" | "false"
                | "null" | "nil" | "namespace" | "using" | "defer" | "go"
        ),
        SyntaxLang::Json | SyntaxLang::YamlToml => matches!(word, "true" | "false" | "null"),
        SyntaxLang::Shell => matches!(
            word,
            "if" | "then" | "else" | "elif" | "fi" | "for" | "in" | "do" | "done" | "while"
                | "case" | "esac" | "function" | "return" | "export" | "local" | "set"
        ),
        SyntaxLang::Sql => matches!(
            word.to_ascii_uppercase().as_str(),
            "SELECT" | "FROM" | "WHERE" | "JOIN" | "LEFT" | "RIGHT" | "INNER" | "ON" | "GROUP"
                | "BY" | "ORDER" | "INSERT" | "INTO" | "VALUES" | "UPDATE" | "SET" | "DELETE"
                | "CREATE" | "TABLE" | "ALTER" | "DROP" | "AND" | "OR" | "NOT" | "NULL" | "AS"
                | "LIMIT" | "DISTINCT"
        ),
        SyntaxLang::Css => matches!(word, "important" | "none" | "auto" | "inherit" | "flex" | "grid"),
        SyntaxLang::Plain => false,
    }
}
