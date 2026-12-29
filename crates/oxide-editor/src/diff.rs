//! Myers O(ND) shortest-edit-script line & inline character diff engine (T022).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiffOp {
    Equal,
    Insert,
    Delete,
}

/// Contiguous changed hunk between `old_text` and `new_text` (0-based line indices).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LineDiffHunk {
    pub old_start: u32,
    pub old_count: u32,
    pub new_start: u32,
    pub new_count: u32,
    pub ops: Vec<(DiffOp, String)>,
}

/// Computes the shortest line-level edit script using Myers O(ND) and groups changes into hunks.
pub fn compute_line_diff(old_text: &str, new_text: &str) -> Vec<LineDiffHunk> {
    let old_lines: Vec<&str> = split_lines_preserving_empty(old_text);
    let new_lines: Vec<&str> = split_lines_preserving_empty(new_text);
    let script = myers_diff(&old_lines, &new_lines);

    let mut hunks = Vec::new();
    let mut old_line = 0u32;
    let mut new_line = 0u32;
    let mut current: Option<LineDiffHunk> = None;

    for (op, item) in script {
        match op {
            DiffOp::Equal => {
                if let Some(hunk) = current.take() {
                    hunks.push(hunk);
                }
                old_line += 1;
                new_line += 1;
            }
            DiffOp::Delete => {
                let hunk = current.get_or_insert_with(|| LineDiffHunk {
                    old_start: old_line,
                    old_count: 0,
                    new_start: new_line,
                    new_count: 0,
                    ops: Vec::new(),
                });
                hunk.old_count += 1;
                hunk.ops.push((DiffOp::Delete, item.to_string()));
                old_line += 1;
            }
            DiffOp::Insert => {
                let hunk = current.get_or_insert_with(|| LineDiffHunk {
                    old_start: old_line,
                    old_count: 0,
                    new_start: new_line,
                    new_count: 0,
                    ops: Vec::new(),
                });
                hunk.new_count += 1;
                hunk.ops.push((DiffOp::Insert, item.to_string()));
                new_line += 1;
            }
        }
    }
    if let Some(hunk) = current {
        hunks.push(hunk);
    }
    hunks
}

/// Computes inline character-level diff spans between two modified lines (merged by consecutive op).
pub fn compute_inline_char_diff(old_line: &str, new_line: &str) -> Vec<(DiffOp, String)> {
    let old_chars: Vec<char> = old_line.chars().collect();
    let new_chars: Vec<char> = new_line.chars().collect();
    let raw = myers_diff(&old_chars, &new_chars);

    let mut merged: Vec<(DiffOp, String)> = Vec::new();
    for (op, ch) in raw {
        if let Some((last_op, buf)) = merged.last_mut() {
            if *last_op == op {
                buf.push(ch);
                continue;
            }
        }
        merged.push((op, ch.to_string()));
    }
    merged
}

/// Generic pure-Rust Myers O(ND) shortest edit script over any `Eq + Copy` sequence.
fn myers_diff<T: Eq + Copy>(a: &[T], b: &[T]) -> Vec<(DiffOp, T)> {
    let n = a.len();
    let m = b.len();
    let max_d = n + m;
    if max_d == 0 {
        return Vec::new();
    }

    let offset = max_d as isize;
    let mut v = vec![0usize; 2 * max_d + 1];
    let mut trace: Vec<Vec<usize>> = Vec::new();

    'outer: for d in 0..=max_d {
        let d_i = d as isize;
        let mut k = -d_i;
        while k <= d_i {
            let mut x = if k == -d_i
                || (k != d_i && v[(k - 1 + offset) as usize] < v[(k + 1 + offset) as usize])
            {
                v[(k + 1 + offset) as usize]
            } else {
                v[(k - 1 + offset) as usize] + 1
            };
            let mut y = (x as isize - k) as usize;
            while x < n && y < m && a[x] == b[y] {
                x += 1;
                y += 1;
            }
            v[(k + offset) as usize] = x;
            if x >= n && y >= m {
                trace.push(v.clone());
                break 'outer;
            }
            k += 2;
        }
        trace.push(v.clone());
    }

    // Backtrack shortest path from (n, m) down to (0, 0).
    let mut ops = Vec::with_capacity(max_d);
    let mut x = n;
    let mut y = m;
    let steps = trace.len().saturating_sub(1);

    for step in (1..=steps).rev() {
        let prev_v = &trace[step - 1];
        let step_i = step as isize;
        let k = x as isize - y as isize;
        let prev_k = if k == -step_i
            || (k != step_i
                && prev_v[(k - 1 + offset) as usize] < prev_v[(k + 1 + offset) as usize])
        {
            k + 1
        } else {
            k - 1
        };
        let prev_x = prev_v[(prev_k + offset) as usize];
        let prev_y = (prev_x as isize - prev_k) as usize;

        while x > prev_x && y > prev_y {
            x -= 1;
            y -= 1;
            ops.push((DiffOp::Equal, a[x]));
        }
        if x == prev_x && y > prev_y {
            y -= 1;
            ops.push((DiffOp::Insert, b[y]));
        } else if y == prev_y && x > prev_x {
            x -= 1;
            ops.push((DiffOp::Delete, a[x]));
        }
    }

    while x > 0 && y > 0 {
        x -= 1;
        y -= 1;
        ops.push((DiffOp::Equal, a[x]));
    }
    ops.reverse();
    ops
}

fn split_lines_preserving_empty(text: &str) -> Vec<&str> {
    if text.is_empty() {
        Vec::new()
    } else {
        text.lines().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_diff_identifies_added_and_modified_hunks() {
        let old = "alpha\nbeta\ngamma\ndelta\n";
        let new = "alpha\nBETA\ngamma\nepsilon\ndelta\n";
        let hunks = compute_line_diff(old, new);
        assert_eq!(hunks.len(), 2);
        assert_eq!(hunks[0].old_start, 1);
        assert_eq!(hunks[0].old_count, 1);
        assert_eq!(hunks[0].new_count, 1);
        assert_eq!(hunks[1].old_start, 3);
        assert_eq!(hunks[1].old_count, 0);
        assert_eq!(hunks[1].new_count, 1);
    }

    #[test]
    fn inline_char_diff_highlights_minimal_edits() {
        let spans = compute_inline_char_diff("let foo = 1;", "let bar = 1;");
        assert!(spans.contains(&(DiffOp::Equal, "let ".into())));
        assert!(spans.contains(&(DiffOp::Delete, "foo".into())));
        assert!(spans.contains(&(DiffOp::Insert, "bar".into())));
        assert!(spans.contains(&(DiffOp::Equal, " = 1;".into())));
    }
}
