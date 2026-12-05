//! Parser mínimo para el formato KeyValues (VDF/ACF) de Valve.

#[derive(Debug, Clone)]
pub enum Vdf {
    Str(String),
    Obj(Vec<(String, Vdf)>),
}

impl Vdf {
    /// Busca una clave (sin distinguir mayúsculas) dentro de un objeto.
    pub fn get(&self, key: &str) -> Option<&Vdf> {
        match self {
            Vdf::Obj(entries) => entries
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(key))
                .map(|(_, v)| v),
            Vdf::Str(_) => None,
        }
    }

    pub fn get_str(&self, key: &str) -> Option<&str> {
        self.get(key).and_then(Vdf::as_str)
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Vdf::Str(s) => Some(s),
            Vdf::Obj(_) => None,
        }
    }

    pub fn entries(&self) -> &[(String, Vdf)] {
        match self {
            Vdf::Obj(entries) => entries,
            Vdf::Str(_) => &[],
        }
    }
}

#[derive(Debug, PartialEq)]
enum Token {
    Open,
    Close,
    Text(String),
}

fn tokenize(src: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut chars = src.chars().peekable();
    while let Some(&c) = chars.peek() {
        match c {
            c if c.is_whitespace() || c == '\u{feff}' => {
                chars.next();
            }
            '{' => {
                chars.next();
                tokens.push(Token::Open);
            }
            '}' => {
                chars.next();
                tokens.push(Token::Close);
            }
            '/' => {
                // Comentario de línea: // ...
                chars.next();
                if chars.peek() == Some(&'/') {
                    for c in chars.by_ref() {
                        if c == '\n' {
                            break;
                        }
                    }
                }
            }
            '"' => {
                chars.next();
                let mut s = String::new();
                while let Some(c) = chars.next() {
                    match c {
                        '"' => break,
                        '\\' => match chars.next() {
                            Some('n') => s.push('\n'),
                            Some('t') => s.push('\t'),
                            Some(other) => s.push(other),
                            None => break,
                        },
                        other => s.push(other),
                    }
                }
                tokens.push(Token::Text(s));
            }
            _ => {
                // Token sin comillas
                let mut s = String::new();
                while let Some(&c) = chars.peek() {
                    if c.is_whitespace() || c == '{' || c == '}' || c == '"' {
                        break;
                    }
                    s.push(c);
                    chars.next();
                }
                tokens.push(Token::Text(s));
            }
        }
    }
    tokens
}

fn parse_obj(tokens: &mut std::iter::Peekable<std::vec::IntoIter<Token>>) -> Vec<(String, Vdf)> {
    let mut entries = Vec::new();
    while let Some(tok) = tokens.next() {
        match tok {
            Token::Close => break,
            Token::Open => {
                // Llave sin clave: la tratamos como objeto anónimo.
                entries.push((String::new(), Vdf::Obj(parse_obj(tokens))));
            }
            Token::Text(key) => match tokens.next() {
                Some(Token::Open) => entries.push((key, Vdf::Obj(parse_obj(tokens)))),
                Some(Token::Text(value)) => entries.push((key, Vdf::Str(value))),
                Some(Token::Close) | None => break,
            },
        }
    }
    entries
}

/// Devuelve el documento completo como un objeto raíz.
pub fn parse(src: &str) -> Vdf {
    let mut tokens = tokenize(src).into_iter().peekable();
    Vdf::Obj(parse_obj(&mut tokens))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_manifest() {
        let src = r#"
"AppState"
{
    "appid"     "228980"
    "name"      "Juego \"genial\""
    "InstallDir"    "C:\\Juegos\\X"
    "UserConfig" { "language" "spanish" }
}"#;
        let doc = parse(src);
        let app = doc.get("appstate").unwrap();
        assert_eq!(app.get_str("APPID"), Some("228980"));
        assert_eq!(app.get_str("name"), Some("Juego \"genial\""));
        assert_eq!(app.get_str("installdir"), Some("C:\\Juegos\\X"));
        assert_eq!(app.get("userconfig").unwrap().get_str("language"), Some("spanish"));
    }
}
