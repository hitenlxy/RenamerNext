//! What differs between an old and a new name, for highlighting.

use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation;

/// A stretch of a name that is only in that name.
pub type Span = Range<usize>;

/// Beyond this many comparisons the middle counts as changed as a whole.
const MAX_CELLS: usize = 40_000;

/// The byte ranges removed from `old` and added in `new`, in visible
/// characters: an emoji is either changed or not.
pub fn changed_spans(old: &str, new: &str) -> (Vec<Span>, Vec<Span>) {
    if old == new {
        return (Vec::new(), Vec::new());
    }
    let a: Vec<(usize, &str)> = old.grapheme_indices(true).collect();
    let b: Vec<(usize, &str)> = new.grapheme_indices(true).collect();
    let mut head = 0;
    while head < a.len() && head < b.len() && a[head].1 == b[head].1 {
        head += 1;
    }
    let mut tail = 0;
    while tail < a.len() - head
        && tail < b.len() - head
        && a[a.len() - 1 - tail].1 == b[b.len() - 1 - tail].1
    {
        tail += 1;
    }
    let (from, to) = (&a[head..a.len() - tail], &b[head..b.len() - tail]);
    let (mut removed, mut added) = (vec![true; from.len()], vec![true; to.len()]);
    if from.len() * to.len() <= MAX_CELLS {
        // Longest common subsequence, from the end so that it reads forwards.
        let width = to.len() + 1;
        let mut best = vec![0u16; (from.len() + 1) * width];
        for i in (0..from.len()).rev() {
            for j in (0..to.len()).rev() {
                best[i * width + j] = if from[i].1 == to[j].1 {
                    best[(i + 1) * width + j + 1] + 1
                } else {
                    best[(i + 1) * width + j].max(best[i * width + j + 1])
                };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < from.len() && j < to.len() {
            if from[i].1 == to[j].1 {
                removed[i] = false;
                added[j] = false;
                i += 1;
                j += 1;
            } else if best[(i + 1) * width + j] >= best[i * width + j + 1] {
                i += 1;
            } else {
                j += 1;
            }
        }
    }
    (spans(from, &removed), spans(to, &added))
}

fn spans(characters: &[(usize, &str)], marked: &[bool]) -> Vec<Span> {
    let mut found: Vec<Span> = Vec::new();
    for ((at, text), _) in characters.iter().zip(marked).filter(|(_, m)| **m) {
        let end = at + text.len();
        match found.last_mut() {
            Some(last) if last.end == *at => last.end = end,
            _ => found.push(*at..end),
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn marked(old: &str, new: &str) -> (Vec<String>, Vec<String>) {
        let (removed, added) = changed_spans(old, new);
        let cut =
            |text: &str, spans: Vec<Span>| spans.into_iter().map(|s| text[s].to_string()).collect();
        (cut(old, removed), cut(new, added))
    }

    #[test]
    fn marks_only_what_changed() {
        let none: Vec<String> = Vec::new();
        assert_eq!(marked("a.txt", "a.txt"), (none.clone(), none.clone()));
        assert_eq!(
            marked("IMG_01.JPG", "京都_01.jpg"),
            (
                vec!["IMG".to_string(), "JPG".into()],
                vec!["京都".to_string(), "jpg".into()]
            )
        );
        assert_eq!(marked("ab.x", "a_b.x"), (none.clone(), vec!["_".into()]));
        assert_eq!(marked("👨‍👩‍👧a", "👨‍👩a"), (vec!["👨‍👩‍👧".into()], vec!["👨‍👩".into()]));
        assert_eq!(marked("", "a"), (none, vec!["a".into()]));
    }

    #[test]
    fn very_long_names_are_marked_as_a_whole() {
        let (old, new) = ("ab".repeat(150), "cb".repeat(150));
        let (removed, added) = changed_spans(&old, &new);
        assert_eq!((removed.len(), added.len()), (1, 1));
    }
}
