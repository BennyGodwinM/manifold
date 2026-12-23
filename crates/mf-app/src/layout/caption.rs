//! The label under an action-bar button: at most two lines, broken only at
//! spaces. A label that does not fit is set smaller, down to a setting, and
//! then shortened with an ellipsis; a word is never split over two lines.

const LINES: usize = 2;
const MORE: char = '\u{2026}';

/// Greedy lines of whole words; a word wider than the line has its own.
fn wrap(label: &str, width: f32, measure: &impl Fn(&str) -> f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in label.split_whitespace() {
        match lines.last_mut() {
            Some(line) if measure(&format!("{line} {word}")) <= width => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    lines
}

fn fits(lines: &[String], width: f32, measure: &impl Fn(&str) -> f32) -> bool {
    lines.len() <= LINES && lines.iter().all(|l| measure(l) <= width)
}

/// `line` cut at its end until it fits with an ellipsis.
fn elide(line: &str, width: f32, measure: &impl Fn(&str) -> f32) -> String {
    let mut kept = line.to_owned();
    loop {
        let text = format!("{}{MORE}", kept.trim_end());
        if measure(&text) <= width || kept.pop().is_none() {
            return text;
        }
    }
}

/// The lines of `label` and the text size they are set in, between `size` and
/// `smallest`. `measure` gives the width of a text at a size.
pub fn lines(
    label: &str,
    width: f32,
    size: f32,
    smallest: f32,
    measure: impl Fn(&str, f32) -> f32,
) -> (Vec<String>, f32) {
    let mut at = size;
    loop {
        let measure = |text: &str| measure(text, at);
        let mut lines = wrap(label, width, &measure);
        if fits(&lines, width, &measure) {
            return (lines, at);
        }
        if at - 0.5 >= smallest {
            at -= 0.5;
            continue;
        }
        if lines.len() > LINES {
            let last = format!("{}{MORE}", lines[LINES - 1]);
            lines.truncate(LINES);
            lines[LINES - 1] = last;
        }
        for line in &mut lines {
            if measure(line) > width {
                *line = elide(line.trim_end_matches(MORE), width, &measure);
            }
        }
        return (lines, at);
    }
}
