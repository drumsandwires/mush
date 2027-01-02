/// Split a shell input line into arguments.
///
/// On Windows `\` is an ordinary character, so paths can be typed as-is.
/// Elsewhere it is an escape, as in a POSIX shell.
/// Returns `None` for unbalanced quotes.
pub fn split_line(input: &str) -> Option<Vec<String>> {
    if cfg!(windows) {
        shlex::split(&keep_backslashes(input))
    } else {
        shlex::split(input)
    }
}

/// Double each `\` outside single quotes, so `shlex` yields it unchanged.
fn keep_backslashes(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let (mut single, mut double) = (false, false);
    for c in input.chars() {
        match c {
            '\'' if !double => single = !single,
            '"' if !single => double = !double,
            '\\' if !single => out.push('\\'),
            _ => {}
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn windows_split(input: &str) -> Option<Vec<String>> {
        shlex::split(&keep_backslashes(input))
    }

    #[test]
    fn keeps_windows_paths() {
        for (input, path) in [
            (r"load fixtures\test.mid", r"fixtures\test.mid"),
            (r#"load "C:\My Songs\test.mid""#, r"C:\My Songs\test.mid"),
            (r"load 'C:\My Songs\test.mid'", r"C:\My Songs\test.mid"),
            (r"load \\server\share\test.mid", r"\\server\share\test.mid"),
            (r#"load "C:\Songs\""#, "C:\\Songs\\"),
        ] {
            assert_eq!(windows_split(input).unwrap(), ["load", path], "{input}");
        }
    }

    #[test]
    fn rejects_unbalanced_quotes() {
        assert_eq!(windows_split(r#"load "test.mid"#), None);
    }
}
