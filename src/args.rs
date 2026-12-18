//! Parsing of memory sizes and shell-style argument strings (used for per-pack JVM / game arguments).

use anyhow::{Result, bail};

/// "4G" / "4096M" / "4096" (MB) -> megabytes.
pub fn parse_mem_mb(s: &str) -> Option<u32> {
    let s = s.trim();
    let (num, mult) = if let Some(n) = s.strip_suffix(['G', 'g']) {
        (n, 1024)
    } else if let Some(n) = s.strip_suffix(['M', 'm']) {
        (n, 1)
    } else {
        (s, 1)
    };
    num.trim()
        .parse::<u32>()
        .ok()
        .and_then(|v| v.checked_mul(mult))
        .filter(|v| *v > 0)
}

/// Split an argument string the way a shell would (quotes and backslashes), without running a shell.
pub fn split_args(s: &str) -> Result<Vec<String>> {
    let mut out = vec![];
    let mut cur = String::new();
    let mut in_token = false;
    let mut quote: Option<char> = None;
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match quote {
            Some(q) if c == q => quote = None,
            Some('"') if c == '\\' => match chars.peek() {
                Some(&n) if n == '"' || n == '\\' => {
                    cur.push(n);
                    chars.next();
                }
                _ => cur.push('\\'),
            },
            Some(_) => cur.push(c),
            None => match c {
                '\'' | '"' => {
                    quote = Some(c);
                    in_token = true;
                }
                '\\' => {
                    cur.push(chars.next().unwrap_or('\\'));
                    in_token = true;
                }
                c if c.is_whitespace() => {
                    if in_token {
                        out.push(std::mem::take(&mut cur));
                        in_token = false;
                    }
                }
                c => {
                    cur.push(c);
                    in_token = true;
                }
            },
        }
    }
    if quote.is_some() {
        bail!("unterminated quote in arguments");
    }
    if in_token {
        out.push(cur);
    }
    if out.iter().any(|a| a.contains('\0')) {
        bail!("arguments must not contain NUL characters");
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_like_a_shell() {
        let v = split_args(r#"-Xss1M -Dname="my pack" 'a b' plain\ space x="q\"uote""#).unwrap();
        assert_eq!(
            v,
            [
                "-Xss1M",
                "-Dname=my pack",
                "a b",
                "plain space",
                "x=q\"uote"
            ]
        );
        assert_eq!(split_args("  \n -a\n-b  ").unwrap(), ["-a", "-b"]);
        assert_eq!(split_args("").unwrap(), Vec::<String>::new());
        assert_eq!(split_args("''").unwrap(), [""]);
        assert!(split_args("-Dx=\"unterminated").is_err());
    }

    #[test]
    fn parses_memory() {
        assert_eq!(parse_mem_mb("4G"), Some(4096));
        assert_eq!(parse_mem_mb("6144M"), Some(6144));
        assert_eq!(parse_mem_mb("2048"), Some(2048));
        assert_eq!(parse_mem_mb(" 8g "), Some(8192));
        assert_eq!(parse_mem_mb("0"), None);
        assert_eq!(parse_mem_mb("lots"), None);
    }
}
