//! Cutting text into passages, sentences and search terms, and estimating what it costs an agent to read.

use std::ops::Range;

/// Characters written without spaces: Chinese and Japanese. Korean has spaces.
pub fn is_cjk(c: char) -> bool {
    matches!(c, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}')
}

/// Whole lines packed to about `size` characters. A longer line is cut after a sentence, or else after a space.
pub fn passages(text: &str, size: usize) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = vec![];
    let mut open: Option<Range<usize>> = None;
    for piece in text.split_inclusive('\n').flat_map(|line| pieces(text, line, size)) {
        open = match open {
            Some(range) if after(text, range.start, size) >= piece.end => Some(range.start..piece.end),
            Some(range) => {
                out.push(range);
                Some(piece)
            }
            None => Some(piece),
        };
    }
    out.extend(open);
    out.into_iter().map(|range| trim(text, range)).filter(|range| !range.is_empty()).collect()
}

fn pieces(text: &str, line: &str, size: usize) -> Vec<Range<usize>> {
    let mut start = line.as_ptr() as usize - text.as_ptr() as usize;
    let end = start + line.len();
    let mut out = vec![];
    while let limit = after(text, start, size)
        && limit < end
    {
        let part = &text[start..limit];
        let cut = part.rfind(['.', '!', '?', '。', '！', '？']).or_else(|| part.rfind(' '));
        let cut = cut.filter(|at| *at > part.len() / 4);
        let next = cut.map_or(limit, |at| start + at + part[at..].chars().next().map_or(1, char::len_utf8));
        out.push(start..next);
        start = next;
    }
    out.push(start..end);
    out
}

/// Where `count` characters after `start` end, or the end of the text.
pub fn after(text: &str, start: usize, count: usize) -> usize {
    text[start..].char_indices().nth(count).map_or(text.len(), |(at, _)| start + at)
}

/// The nearest character boundary at or before `at`.
pub fn floor(text: &str, at: usize) -> usize {
    (0..=at.min(text.len())).rev().find(|at| text.is_char_boundary(*at)).unwrap_or(0)
}

fn trim(text: &str, range: Range<usize>) -> Range<usize> {
    let part = &text[range.clone()];
    let start = range.start + (part.len() - part.trim_start().len());
    start..(start + part.trim().len())
}

/// Sentences and lines, in order. Together they cover everything but white space.
pub fn sentences(text: &str) -> Vec<Range<usize>> {
    let mut out = vec![];
    let mut start = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        let next = chars.peek().map(|(_, c)| *c);
        let ends = match c {
            '\n' | '。' | '！' | '？' => true,
            '.' | '!' | '?' => next.is_none_or(char::is_whitespace),
            _ => false,
        };
        if ends || next.is_none() {
            let end = at + c.len_utf8();
            out.push(trim(text, start..end));
            start = end;
        }
    }
    out.retain(|range| !range.is_empty());
    out
}

pub fn is_question(sentence: &str) -> bool {
    sentence.trim_end().ends_with(['?', '？', '؟'])
}

/// Text as the word index gets it. Runs of Chinese and Japanese become pairs of characters, because they have no spaces
/// to split on. The last character also stands alone, or a question of just that one character could not find it.
pub fn indexable(text: &str) -> String {
    pairs(text, true)
}

fn pairs(text: &str, with_last: bool) -> String {
    if !text.chars().any(is_cjk) {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len() * 2);
    let mut last = None;
    let mut alone = false;
    for c in text.chars().chain(['\n']) {
        if is_cjk(c) {
            if let Some(before) = last {
                out.extend([' ', before, c]);
            }
            alone = last.is_none();
            last = Some(c);
            continue;
        }
        if let Some(before) = last.take() {
            if alone || with_last {
                out.extend([' ', before]);
            }
            out.push(' ');
        }
        out.push(c);
    }
    out.pop();
    out
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty())
}

/// The different words of a question, as the word index sees them. Nobody asks with more than a hundred.
pub fn terms(text: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for word in words(&pairs(&text.to_lowercase(), false)) {
        if !out.iter().any(|seen| seen == word) {
            out.push(word.to_string());
        }
        if out.len() == 100 {
            break;
        }
    }
    out
}

/// The words of a quote in their order, as they stand in the word index of the text it was taken from.
pub fn phrase(quote: &str) -> String {
    let text = indexable(quote);
    let mut words: Vec<&str> = words(&text).collect();
    // The text may go on where the quote ends, and then its last character does not stand alone there.
    if words.len() > 1 && words.last().is_some_and(|word| word.chars().all(is_cjk)) {
        words.pop();
    }
    words.join(" ")
}

pub fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Without the differences that do not matter: spaces, capitals and the last full stop.
pub fn plain(text: &str) -> String {
    let words = one_line(text).to_lowercase();
    words.trim_end_matches(['.', '。']).to_string()
}

/// Whether these words are in the text, in this order. Signs, spaces and capitals do not matter, because agents change
/// them when they copy. Where the quote has "…", the text may say more.
pub fn says(text: &str, quote: &str) -> bool {
    let bare = |text: &str| words(&text.to_lowercase()).collect::<Vec<_>>().join(" ");
    let text = bare(text);
    let mut rest = text.as_str();
    let mut parts = parts(quote).map(bare).filter(|part| !part.is_empty()).peekable();
    parts.peek().is_some() && parts.all(|part| rest.split_once(&part).map(|(_, after)| rest = after).is_some())
}

/// A quote in the pieces between its "…".
pub fn parts(quote: &str) -> impl Iterator<Item = &str> {
    quote.split('…').flat_map(|part| part.split("..."))
}

/// The first line of a message, short enough for a list.
pub fn title(text: &str) -> String {
    text.lines().find(|line| !line.trim().is_empty()).unwrap_or_default().trim().chars().take(80).collect()
}

/// Cuts text so that an agent reads at most about `most` tokens. `…` marks the cut.
pub fn clip(text: &str, most: usize) -> std::borrow::Cow<'_, str> {
    let mut end = text.len();
    while end > 0 && tokens(&text[..end]) > most {
        end = floor(text, end * 7 / 8);
    }
    if end == text.len() { text.into() } else { format!("{}…", text[..end].trim_end()).into() }
}

/// An English word without its ending, roughly. For showing matches; the word index has a better one.
pub fn stem(word: &str) -> &str {
    let bare =
        ["ing", "ed", "es", "s", "e"].iter().find_map(|end| word.strip_suffix(end).filter(|rest| rest.len() > 2));
    bare.unwrap_or(word)
}

/// About how many tokens a model reads for this text. On real sessions it says 5% too many for English and 17% too many
/// for Chinese (medians against o200k), so a budget holds.
pub fn tokens(text: &str) -> usize {
    let mut count = 0.0;
    let mut run = 0;
    for c in text.chars().chain([' ']) {
        if c.is_alphanumeric() && !is_cjk(c) {
            run += if c.is_ascii() { 1 } else { 2 };
            continue;
        }
        if run > 0 {
            count += if run <= 7 { 1.0 } else { run as f32 / 5.0 };
            run = 0;
        }
        count += match c {
            ' ' => 0.0,
            '\n' => 0.5,
            _ if is_cjk(c) => 0.9,
            _ => 0.8,
        };
    }
    count.ceil() as usize
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn passages_keep_lines_whole_and_cut_long_ones_after_a_sentence() {
        let text = "one\ntwo\n\nthree";
        assert_eq!(passages(text, 9).iter().map(|r| &text[r.clone()]).collect::<Vec<_>>(), ["one\ntwo", "three"]);
        let long = format!("{}. {}", "a ".repeat(30).trim(), "b ".repeat(30).trim());
        let parts = passages(&long, 80);
        assert!(long[parts[0].clone()].ends_with('.'), "{parts:?}");
    }

    #[test]
    fn chinese_becomes_pairs_and_the_rest_stays() {
        assert_eq!(terms("用 pnpm 安装依赖 pnpm"), ["用", "pnpm", "安装", "装依", "依赖"]);
        assert_eq!(terms("It's snake_case, v2.0"), ["it", "s", "snake", "case", "v2", "0"]);
        assert_eq!(words(&indexable("用 安装依赖")).collect::<Vec<_>>(), ["用", "安装", "装依", "依赖", "赖"]);
        assert_eq!(phrase("安装，依赖"), "安装 装 依赖");
    }

    #[test]
    fn sentences_do_not_break_versions_or_file_names() {
        let text = "Use v2.0 of main.rs. Then run it!\nDone";
        let parts: Vec<_> = sentences(text).into_iter().map(|r| &text[r]).collect();
        assert_eq!(parts, ["Use v2.0 of main.rs.", "Then run it!", "Done"]);
    }

    proptest! {
        #[test]
        fn nothing_but_white_space_is_lost(text in "[a-z。.! \n日本é]{0,400}", size in 8usize..80) {
            for ranges in [passages(&text, size), sentences(&text)] {
                let kept: String = ranges.iter().map(|r| &text[r.clone()]).collect();
                let bare = |t: &str| t.split_whitespace().collect::<String>();
                prop_assert_eq!(bare(&kept), bare(&text));
                prop_assert!(ranges.windows(2).all(|w| w[0].end <= w[1].start));
            }
        }
    }
}
