use serde_json::Value;
use std::io::Write;

/// Runs `program` in node (fed on stdin, so its size is not bound by the command line) and
/// parses what it prints as JSON. Without node the test fails and says why: a green run
/// proves nothing about the page when the page code did not run.
pub fn run(program: &str, test: &str) -> Value {
    let child = std::process::Command::new("node")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn();
    let out = match child {
        Ok(mut child) => {
            let mut stdin = child.stdin.take().unwrap();
            let _ = stdin.write_all(program.as_bytes());
            drop(stdin);
            child.wait_with_output().unwrap()
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => panic!(
            "{test}: node is not available ({e}): the dashboard page tests run the page code in node; install node on this runner"
        ),
        Err(e) => panic!("node did not start: {e}"),
    };
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

/// The source of `function <name>(` in `script`, up to its balanced closing brace, with line
/// ends as LF whatever the checkout has.
pub fn function(script: &str, name: &str) -> String {
    let text = script.replace("\r\n", "\n");
    let start = text
        .find(&format!("function {name}("))
        .unwrap_or_else(|| panic!("function {name} in the page code"));
    let open = start + text[start..].find('{').unwrap();
    let mut depth = 0usize;
    for (i, c) in text[open..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return text[start..open + i + 1].to_string();
                }
            }
            _ => {}
        }
    }
    panic!("function {name} has no closing brace")
}
