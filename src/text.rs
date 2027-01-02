//! Cutting text into passages, sentences and search terms, and estimating what it costs an agent to read.

use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;
use unicode_normalization::UnicodeNormalization;

/// Characters written without spaces: Chinese and Japanese. Korean has spaces.
pub fn is_cjk(c: char) -> bool {
    matches!(c, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}')
}

/// A sign that belongs to the letter before it.
pub fn is_accent(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}')
}

/// A word in small letters and without accents, as the word index compares it.
pub fn bare(word: &str) -> String {
    let lower = word.to_lowercase();
    if lower.is_ascii() || lower.chars().any(is_cjk) { lower } else { lower.nfd().filter(|c| !is_accent(*c)).collect() }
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

/// An accent that is a character of its own belongs to its word, as macOS writes them and as a small "İ" has one.
pub fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric() && !is_accent(c)).filter(|word| word.chars().any(char::is_alphanumeric))
}

/// The different words of a question, as the word index sees them, at most a hundred. The last one stands last, because it
/// may still be typed.
pub fn terms(text: &str) -> Vec<String> {
    let text = pairs(&text.to_lowercase(), false);
    let Some(last) = words(&text).last() else { return vec![] };
    let mut out: Vec<String> = vec![];
    for word in words(&text) {
        if out.len() == 99 {
            break;
        }
        if word != last && !out.iter().any(|seen| seen == word) {
            out.push(word.to_string());
        }
    }
    out.push(last.to_string());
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

/// With `>` before each line but the first, whatever kind of line break it has.
pub fn quoted(text: &str) -> String {
    let breaks = ['\n', '\r', '\u{b}', '\u{c}', '\u{85}', '\u{2028}', '\u{2029}'];
    text.replace("\r\n", "\n").split(breaks).collect::<Vec<_>>().join("\n> ")
}

pub fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Without the differences that do not matter: spaces, capitals and the last full stop.
pub fn plain(text: &str) -> String {
    exact(text).trim_end_matches(['.', '。']).to_string()
}

/// Whether these words are in the text, in this order. Signs, spaces and capitals do not matter, because agents change
/// them when they copy. Where the quote has "…", the text may say more, also in the middle of a word.
pub fn says(text: &str, quote: &str) -> bool {
    Said::new(text).has(&Quote::new(quote))
}

/// Where a quote begins in the text that [`says`] it, or else where its longest word is.
pub fn place_of(text: &str, quote: &str) -> Option<usize> {
    let all: Vec<&str> = words(text).collect();
    let first = parts(quote).map(|part| words(part).collect::<Vec<_>>()).find(|part| !part.is_empty())?;
    let is_same = |(one, other): (&&str, &&str)| one.to_lowercase() == other.to_lowercase();
    let found = all.windows(first.len()).find(|some| some.iter().zip(&first).all(is_same));
    // Words without spaces between them may begin in the middle of another.
    let longest = || words(quote).max_by_key(|word| word.len()).and_then(|word| find(text, word));
    found.map(|some| some[0].as_ptr() as usize - text.as_ptr() as usize).or_else(|| find(text, quote)).or_else(longest)
}

/// Where these words begin in the text. Capitals do not matter.
fn find(text: &str, words: &str) -> Option<usize> {
    let small = |text: &str| text.chars().flat_map(char::to_lowercase).collect::<Vec<_>>();
    let words = small(words);
    let is_there =
        |at: usize| text[at..].chars().flat_map(char::to_lowercase).take(words.len()).eq(words.iter().copied());
    text.char_indices().map(|(at, _)| at).find(|at| !words.is_empty() && is_there(*at))
}

/// A text letter for letter and sign for sign, for [`holds`]. Only capitals and the kind of spaces do not matter.
pub fn exact(text: &str) -> String {
    one_line(text).to_lowercase()
}

/// Whether these words stand in a text exactly so, and not as a part of another word or number: 5 is not in -5 or 5.5.
/// Both are as [`exact`] gives them.
pub fn holds(text: &str, words: &str) -> bool {
    let is_edge = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric() && !is_accent(c));
    let is_digit = |c: char| c.is_ascii_digit();
    let is_whole = |at: usize| {
        let (before, after) = (&text[..at], &text[at + words.len()..]);
        let goes_on = after.starts_with('%') || after.trim_start_matches(['.', ',']).starts_with(is_digit);
        let is_cut = words.starts_with(is_digit) && before.ends_with(['-', '−', '+', '.', ',', '<', '>', '='])
            || words.ends_with(is_digit) && goes_on;
        !is_cut && is_edge(before.chars().next_back()) && is_edge(after.chars().next())
    };
    !words.is_empty() && text.match_indices(words).any(|(at, _)| is_whole(at))
}

/// Whether these are the same words, whatever stands between them.
pub fn is_same(one: &str, other: &str) -> bool {
    only_words(one) == only_words(other)
}

/// A text for `says`, for many quotes.
#[derive(PartialEq)]
pub struct Said(String);

/// A quote for `says`, for many texts.
pub struct Quote(Vec<String>);

impl Said {
    pub fn new(text: &str) -> Said {
        Said(only_words(text))
    }

    pub fn has(&self, Quote(parts): &Quote) -> bool {
        // From Thai on, scripts have no spaces between words, or hang endings on them.
        let is_edge = |one: Option<char>, other: Option<char>| {
            [one, other].iter().any(|c| c.is_none_or(|c| c == ' ' || c >= '\u{e00}'))
        };
        let mut rest = self.0.as_str();
        // The second look is slow, and most texts do not get there.
        !parts.is_empty()
            && parts.iter().all(|part| rest.contains(part.as_str()))
            && parts.iter().enumerate().all(|(n, part)| {
                // "Go, go" is in "Chicago. Go, go", but not where its letters are first.
                let end = rest.char_indices().map(|(at, _)| at).find_map(|at| {
                    let after = rest[at..].strip_prefix(part.as_str())?;
                    let is_whole = (n > 0 || is_edge(rest[..at].chars().next_back(), part.chars().next()))
                        && (n + 1 < parts.len() || is_edge(part.chars().next_back(), after.chars().next()));
                    is_whole.then_some(after)
                });
                end.map(|after| rest = after).is_some()
            })
    }
}

impl Quote {
    pub fn new(quote: &str) -> Quote {
        Quote(parts(quote).map(only_words).filter(|part| !part.is_empty()).collect())
    }
}

/// What is erased, to find the notes in which some of it can still be read: a sentence of the one stands in the other. One
/// of less than three words has to be a sentence in both.
#[derive(Default)]
pub struct Gone {
    /// Every three words in a row.
    threes: HashSet<u64>,
    short: HashSet<u64>,
    /// The words of the longer sentences, by the first three.
    long: HashMap<u64, HashSet<Vec<u64>>>,
}

impl Gone {
    pub fn add(&mut self, text: &str) {
        self.threes.extend(numbers(text).windows(3).map(number));
        for sentence in said(text) {
            match sentence.get(..3) {
                Some(start) => _ = self.long.entry(number(start)).or_default().insert(sentence),
                None => _ = self.short.insert(number(&sentence)),
            }
        }
    }

    pub fn is_in(&self, text: &str) -> bool {
        let words = numbers(text);
        let stands_here = |at: usize| {
            let these = words.get(at..at + 3).and_then(|start| self.long.get(&number(start)));
            these.is_some_and(|these| these.iter().any(|one| words[at..].starts_with(one)))
        };
        let stands_there = |sentence: Vec<u64>| match sentence.len() {
            0..3 => self.short.contains(&number(&sentence)),
            _ => sentence.windows(3).all(|three| self.threes.contains(&number(three))),
        };
        (0..words.len()).any(stands_here) || said(text).any(stands_there)
    }
}

/// The sentences of a text or quote, each in the numbers of its words. A sign ends one also before a closing mark. In "Noted:
/// we ship on Friday." they are what stands after the colon, and what is before it only if that is no mere label.
fn said(text: &str) -> impl Iterator<Item = Vec<u64>> {
    let is_end = |(at, c): &(usize, char)| match c {
        '\n' | '…' | '。' | '！' | '？' => true,
        '.' | '!' | '?' | ':' | ';' => !text[at + 1..].starts_with(char::is_alphanumeric),
        _ => false,
    };
    let ends = text.char_indices().filter(is_end).map(|(at, c)| at + c.len_utf8()).chain([text.len()]);
    let mut start = 0;
    let sentences = ends.map(move |end| &text[std::mem::replace(&mut start, end)..end]);
    sentences.filter_map(|sentence| {
        let words = numbers(sentence);
        let least = if sentence.ends_with([':', ';']) { 3 } else { 1 };
        (words.len() >= least).then_some(words)
    })
}

/// A number for each word, because many texts are compared.
fn numbers(text: &str) -> Vec<u64> {
    words(&pairs(&text.nfc().collect::<String>().to_lowercase(), false)).map(number).collect()
}

pub fn number<T: Hash + ?Sized>(what: &T) -> u64 {
    let mut hasher = DefaultHasher::new();
    what.hash(&mut hasher);
    hasher.finish()
}

fn only_words(text: &str) -> String {
    words(&text.to_lowercase()).collect::<Vec<_>>().join(" ")
}

/// A quote in the pieces between its "…".
pub fn parts(quote: &str) -> impl Iterator<Item = &str> {
    quote.split('…').flat_map(|part| part.split("..."))
}

/// The first line of a message, short enough for a list. It ends after a word, unless there are no spaces.
pub fn title(text: &str) -> String {
    let line = text.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or_default();
    let Some((most, next)) = line.char_indices().nth(80) else { return line.into() };
    let end = line[..most + next.len_utf8()].rfind(char::is_whitespace).filter(|end| *end > most / 2).unwrap_or(most);
    format!("{}…", line[..end].trim_end_matches([' ', ',', ';', ':', '.']))
}

/// Cuts text so that an agent reads at most about `most` tokens, with the `…` that marks the cut.
pub fn clip(text: &str, most: usize) -> std::borrow::Cow<'_, str> {
    let mut end = text.len();
    while end > 0 && tokens(&text[..end]) + (end < text.len()) as usize > most {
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

/// About how many tokens a model reads for this text. Against o200k, on pieces of real sessions as long as an answer, it is
/// 0 to 7% too many in the median. In 1 of 20 it is too few, by more than 2% in English and Portuguese and 6% in Chinese.
pub fn tokens(text: &str) -> usize {
    let mut count = 0.0;
    // The word or number so far: its letters, those of them that English does not have, and its digits.
    let (mut letters, mut foreign, mut digits) = (0, 0, 0);
    for c in text.chars().chain([' ']) {
        if c.is_ascii_digit() {
            digits += 1;
            continue;
        }
        if c.is_alphanumeric() && !is_cjk(c) {
            letters += 1;
            foreign += !c.is_ascii() as usize;
            continue;
        }
        let long = (letters + digits) as f32;
        count += match (letters, foreign, digits) {
            (0, _, 0) => 0.0,
            (0, _, _) => 1.5 + long / 3.0,
            (_, _, 1..) => 1.2 + long * 0.4,
            (_, 1.., _) => 0.85 + long * 0.24,
            (..=7, ..) => 1.05,
            _ => long * 0.22 - 0.4,
        };
        (letters, foreign, digits) = (0, 0, 0);
        count += match c {
            ' ' => 0.0,
            '\n' => 0.5,
            _ if is_cjk(c) => 0.82,
            _ => 0.67,
        };
    }
    count.ceil() as usize
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn a_long_title_ends_after_a_word() {
        assert_eq!(title("\n  Run it \nand more"), "Run it");
        let line = "Write a page about the harbour, with the tides of the week, and then the opening hours of it";
        assert_eq!(title(line), "Write a page about the harbour, with the tides of the week, and then the opening…");
        assert_eq!(title(&line[..80]), &line[..80]);
        assert_eq!(title(&format!("{}, everything", "w".repeat(72))), format!("{}…", "w".repeat(72)));
        assert_eq!(title(&"潮".repeat(200)), format!("{}…", "潮".repeat(80)));
    }

    #[test]
    fn words_are_found_whatever_their_capitals() {
        let text = "Ich bin gegen ERDNÜSSE allergisch. İyi.";
        assert_eq!(find(text, "erdnüsse ALLERGISCH"), text.find("ERDNÜSSE"));
        assert_eq!((find(text, "iyi"), find(text, ""), find(text, "nuts")), (None, None, None));
        // Nor the signs and spaces that an agent changed.
        let text = "I can eat peanuts, is what I thought. But I  NEVER eat peanuts: they make me ill. 我不吃花生。";
        for quote in ["i never eat peanuts, they make me ill", "I never eat peanuts … ill"] {
            assert_eq!(place_of(text, quote), text.find("I  NEVER"), "{quote}");
        }
        assert_eq!((place_of(text, "不吃花生"), place_of(text, "…")), (text.find("不吃"), None));
    }

    #[test]
    fn tokens_are_counted_about_as_a_model_does() {
        // The numbers are those of o200k.
        for (text, real) in [
            ("The harbour master answers on channel 12, and only until six.", 14),
            (
                "Die Hafenverwaltungsgesellschaft veröffentlicht die Gezeitenvorhersage täglich um sechs Uhr, außer an Feiertagen.",
                22,
            ),
            ("アプリは国全体の地図ではなく、最後に訪れた港で開く必要があります。", 24),
            ("| q129 | 1,107 | 0.98 | 12:34:56 |\n|---|---|---|---|\n", 30),
            ("/Users/someone/.t3/worktrees/nightbook/t3-a9eeeb46-f3d8212b5f2a4080/bench/compare/README.md", 38),
        ] {
            let ours = tokens(text);
            assert!(ours * 10 >= real * 9 && ours * 10 <= real * 14, "{ours} for {real}: {text}");
        }
    }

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
        assert_eq!(terms("用 pnpm 安装依赖 pnpm"), ["用", "安装", "装依", "依赖", "pnpm"]);
        assert_eq!(terms("It's snake_case, v2.0"), ["it", "s", "snake", "case", "v2", "0"]);
        assert_eq!(words(&indexable("用 安装依赖")).collect::<Vec<_>>(), ["用", "安装", "装依", "依赖", "赖"]);
        assert_eq!(phrase("安装，依赖"), "安装 装 依赖");
    }

    #[test]
    fn an_accent_belongs_to_its_word() {
        let [composed, apart] = ["résumé", "re\u{301}sume\u{301}"];
        assert_eq!(words(&format!("{composed}, {apart} \u{301}")).collect::<Vec<_>>(), [composed, apart]);
        assert_eq!(terms(apart).len(), 1);
        assert_eq!(terms("İzmir").len(), 1);
    }

    #[test]
    fn a_quote_is_whole_words() {
        for (text, quote) in [
            ("Always use pnpm here.", "use PNPM"),
            ("Always run the tests, then ship.", "always … ship"),
            ("Chicago. Go, go!", "Go, go!"),
            ("Configuration first", "Config… first"),
            ("先安装依赖。", "安装"),
            ("Use安装pnpm", "安装"),
            ("화요일까지 보내 주세요", "화요일"),
            ("ส่งรายงานวันศุกร์", "วันศุกร์"),
        ] {
            assert!(says(text, quote), "{quote}");
        }
        for (text, quote) in
            [("Yesterday it rained.", "yes"), ("The cargo on the ship", "go on"), ("Yes", "…"), ("", "")]
        {
            assert!(!says(text, quote), "{quote}");
        }
    }

    #[test]
    fn what_is_erased_is_found_where_a_sentence_of_it_stands() {
        let is_in = |gone: &[&str], text: &str| {
            let mut all = Gone::default();
            gone.iter().for_each(|one| all.add(one));
            all.is_in(text)
        };
        let gone = ["The launch is called Blue Heron, and it is secret. Use tabs.", "The client is Juniper.\nYes!"];
        for text in [
            "the launch is called blue heron",
            "The client is Juniper. … And nothing else.",
            "They said that the client is Juniper, twice.",
            "Decision: the client is Juniper",
            "It’s so: “The client is Juniper.” (She said it.)",
            "Never spaces. Use tabs!",
        ] {
            assert!(is_in(&gone, text), "{text}");
        }
        let gone = [&gone[..], &["Note: it is slow. See https://example.com/a"]].concat();
        for text in [
            "Note: the office is closed.",
            "https://github.com/x is the place",
            "",
            "…",
            "The client is new.",
            "Blue Heron",
            "Yes, but use tabs only",
            "The launch is called off.",
        ] {
            assert!(!is_in(&gone, text), "{text}");
        }
        assert!(is_in(&["“We ship on Friday.” Keep it quiet."], "The team confirmed that we ship on Friday."));
        assert!(is_in(&["Le résumé est prêt."], "Le re\u{301}sume\u{301} est pre\u{302}t"));
        assert!(!is_in(&["Use v2.0 here."], "The 0 here is wrong.") && is_in(&["Use v2.0 here."], "Use v2.0 here"));
        assert!(is_in(&["先安装依赖。然后运行测试。"], "安装依赖！") && !is_in(&["先安装依赖。"], "依赖安装"));
    }

    #[test]
    fn the_last_word_of_a_long_question_counts() {
        let long: String = (0..150).map(|n| format!("p{n} ")).collect();
        let terms = terms(&(long + "otter"));
        assert_eq!((terms.len(), terms.last().unwrap().as_str()), (100, "otter"));
    }

    #[test]
    fn a_name_is_in_a_text_only_as_it_is_written_there() {
        let text = "The old script, pnpm-lock, deleted\nbackups by mistake. Push to main? Never!";
        for name in ["script", "PNPM-lock", "deleted backups", "push to main", "Never!"] {
            assert!(holds(&exact(text), &exact(name)), "{name}");
        }
        for name in ["", "delete backups", "deleted backup", "backups!", "by-mistake", "scripts", "old pnpm"] {
            assert!(!holds(&exact(text), &exact(name)), "{name}");
        }
        for (text, is_in) in [("at 5, or", true), ("at 5.", true), ("at 5.5", false), ("at -5", false), ("5%", false)] {
            assert_eq!(holds(text, "5"), is_in, "{text}");
        }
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
