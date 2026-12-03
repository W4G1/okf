fn strip_cr_before_lf(text: &str) -> String {
    text.replace("\r\n", "\n")
}

fn collect_then_join(body: &str) -> String {
    let lines: Vec<&str> = body.lines().collect();
    // ruleid: okf-lines-join-roundtrip
    lines.join("\n")
}

fn map_then_join(body: &str) -> String {
    let mut lines: Vec<String> = body.lines().map(ToString::to_string).collect();
    lines.push(String::new());
    // ruleid: okf-lines-join-roundtrip
    let mut result = lines.join("\n");
    if body.ends_with('\n') {
        result.push('\n');
    }
    result
}

fn loop_then_join(body: &str) -> String {
    let mut out_lines = Vec::new();
    for line in body.lines() {
        out_lines.push(line.trim_end());
    }
    // ruleid: okf-lines-join-roundtrip
    out_lines.join("\n")
}

fn slice_then_join(text: &str, end: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    // ruleid: okf-lines-join-roundtrip
    lines[end + 1..].join("\n")
}

fn normalized(text: &str, end: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    // ok: okf-lines-join-roundtrip
    strip_cr_before_lf(&lines[end + 1..].join("\n"))
}

fn inclusive(body: &str) -> String {
    let parts: Vec<&str> = body.split_inclusive('\n').collect();
    // ok: okf-lines-join-roundtrip
    parts.concat()
}

fn join_without_lines(items: &[&str]) -> String {
    // ok: okf-lines-join-roundtrip
    items.join("\n")
}

fn join_with_comma(body: &str) -> String {
    let lines: Vec<&str> = body.lines().collect();
    // ok: okf-lines-join-roundtrip
    lines.join(", ")
}
