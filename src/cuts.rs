//! What was cut out of a record after it was written, because a later rule, here or on another computer, knew it to be a
//! secret. Two computers can cut different parts of the same record. Merging cuts both.

use crate::{
    record::{Added, Body},
    redact::secrets,
};
use serde::{Deserialize, Serialize};
use std::ops::Range;

/// Which string of the record, and where in it as it was first written. In order, and none touches the next.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cuts(Vec<(u32, u32, u32)>);

/// Stands where something was cut out.
pub const GONE: &str = "[secret removed]";

type Places = Vec<Range<usize>>;

impl Cuts {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Whether these can have been cut out of this.
    pub fn fit(&self, body: &Body) -> bool {
        let mut body = body.clone();
        let strings = body.strings();
        self.0.iter().all(|(n, start, end)| (*n as usize) < strings.len() && start < end)
            && self.0.windows(2).all(|two| (two[0].0, two[0].2) < (two[1].0, two[1].1))
            && (0..).zip(strings).all(|(n, text)| Rest::of(text, &self.of(n)).is_some())
    }

    /// Makes one out of two records of the same moment. They are the same but for what was cut out, unless somebody
    /// cheats. What is not the same in both counts as cut, so it does not matter who hears of which first.
    pub fn join(&mut self, body: &mut Body, more: &Cuts, other: &Body) {
        let (mut first, mut second) = (body.clone(), other.clone());
        let added = Added::take(&mut first).join(Added::take(&mut second));
        let (one, two) = (frame(&first), frame(&second));
        let mut cuts = Cuts::default();
        let (ours, theirs) = if one < two { (more, &*self) } else { (&*self, more) };
        if one < two {
            std::mem::swap(&mut first, &mut second);
        }
        let mut result = first.clone();
        let mut others = second.strings().into_iter();
        for ((n, text), out) in (0..).zip(first.strings()).zip(result.strings()) {
            let rest = Rest::of(text, &ours.of(n)).unwrap_or_default();
            let other =
                others.next().filter(|_| one == two).map(|text| Rest::of(text, &theirs.of(n)).unwrap_or_default());
            let common = other.map_or(Rest { pieces: vec![], long: rest.long }, |other| rest.common(&other));
            *out = common.write(n, &mut cuts);
        }
        added.give(&mut result);
        (*self, *body) = (cuts, result);
    }

    /// Cuts out what the rules here find.
    pub fn clean(&mut self, body: &mut Body) {
        if !self.fit(body) {
            *self = Cuts::default();
        }
        Added::take(body).clean().give(body);
        // What is left can look like a secret once more. It gets shorter each time.
        loop {
            let (mut cuts, mut copy) = (Cuts::default(), body.clone());
            for ((n, text), out) in (0..).zip(body.strings()).zip(copy.strings()) {
                let old = self.of(n);
                let found = joined(secrets(text).into_iter().map(|range| written(range, &old)).collect());
                let rest = Rest::of(text, &old).unwrap_or_default();
                *out = rest.without(&found).write(n, &mut cuts);
            }
            if cuts == *self {
                return;
            }
            (*self, *body) = (cuts, copy);
        }
    }

    fn of(&self, string: u32) -> Places {
        self.0.iter().filter(|(n, ..)| *n == string).map(|(_, start, end)| *start as usize..*end as usize).collect()
    }
}

/// All of a record that is not text. Two with different ones have nothing in common.
fn frame(body: &Body) -> String {
    let mut body = body.clone();
    body.strings().into_iter().for_each(String::clear);
    serde_json::to_string(&body).unwrap_or_default()
}

/// What is left of a text: the pieces with their places in the text as it was written, and how long that was.
#[derive(Default)]
struct Rest<'a> {
    pieces: Vec<(usize, &'a str)>,
    long: usize,
}

impl<'a> Rest<'a> {
    /// `None` if these were not cut out of this text, or if it was so long that its places do not fit into our numbers.
    fn of(text: &'a str, cuts: &[Range<usize>]) -> Option<Rest<'a>> {
        let (mut pieces, mut text, mut from) = (vec![], text, 0);
        for cut in cuts {
            let (piece, after) = text.split_at_checked(cut.start.checked_sub(from)?)?;
            pieces.push((from, piece));
            (text, from) = (after.strip_prefix(GONE)?, cut.end);
        }
        pieces.push((from, text));
        let long = from + text.len();
        u32::try_from(long).ok().map(|_| Rest { long, pieces })
    }

    fn without(&self, cuts: &[Range<usize>]) -> Rest<'a> {
        let mut pieces = vec![];
        for (at, piece) in &self.pieces {
            let (mut from, end) = (*at, at + piece.len());
            for cut in cuts.iter().filter(|cut| cut.start < end && cut.end > *at) {
                pieces.push((from, piece.get(from - at..cut.start.max(from) - at).unwrap_or_default()));
                from = cut.end.min(end);
            }
            pieces.push((from, piece.get(from - at..).unwrap_or_default()));
        }
        Rest { pieces, long: self.long }
    }

    /// The characters that are the same in both. Of texts that were not equally long, none are.
    fn common(&self, other: &Rest) -> Rest<'a> {
        let (mut pieces, mut others) = (vec![], other.pieces.iter().peekable());
        for (at, piece) in self.pieces.iter().filter(|_| self.long == other.long) {
            let mut from = 0;
            for (n, c) in piece.char_indices() {
                let (place, end) = (at + n, n + c.len_utf8());
                while others.next_if(|(at, piece)| at + piece.len() <= place).is_some() {}
                let theirs = others.peek().and_then(|(at, other)| other.as_bytes().get(place.checked_sub(*at)?..));
                if !theirs.is_some_and(|theirs| theirs.starts_with(&piece.as_bytes()[n..end])) {
                    pieces.push((at + from, &piece[from..n]));
                    from = end;
                }
            }
            pieces.push((at + from, &piece[from..]));
        }
        Rest { pieces, long: self.long.max(other.long) }
    }

    /// The text with a mark for each gap, which goes into `cuts`.
    fn write(&self, n: u32, cuts: &mut Cuts) -> String {
        let (mut text, mut end) = (String::new(), 0);
        for (at, piece) in self.pieces.iter().filter(|(_, piece)| !piece.is_empty()).chain([&(self.long, "")]) {
            if *at > end {
                text += GONE;
                cuts.0.push((n, end as u32, *at as u32));
            }
            text += piece;
            end = at + piece.len();
        }
        text
    }
}

/// In order, with those that overlap or touch as one.
fn joined(mut places: Places) -> Places {
    places.sort_unstable_by_key(|place| (place.start, place.end));
    let mut out = Places::new();
    for place in places {
        match out.last_mut() {
            Some(last) if place.start <= last.end => last.end = last.end.max(place.end),
            _ => out.push(place),
        }
    }
    out
}

/// Where a range of the text without `cuts` is in the text as it was written. If it reaches into a cut, that belongs to
/// it.
fn written(range: Range<usize>, cuts: &[Range<usize>]) -> Range<usize> {
    let (mut start, mut end) = (range.start, range.end);
    // What came before a cut is already counted as in the text as it was written.
    for cut in cuts {
        let after = cut.start + GONE.len();
        let longer = |place: usize| place - GONE.len() + cut.len();
        start = if start >= after { longer(start) } else { start.min(cut.start) };
        end = if end >= after {
            longer(end)
        } else if end > cut.start {
            cut.end
        } else {
            end
        };
    }
    start..end
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::{Id, Note};
    use proptest::prelude::*;

    fn note(text: &str) -> Body {
        Body::Note(Note { id: Id::of(&["n"]), text: text.into(), quote: Some(text.into()), ..Note::default() })
    }

    fn text(body: &Body) -> &str {
        let Body::Note(note) = body else { panic!() };
        &note.text
    }

    /// A note without these places.
    fn cut(text: &str, places: &[(usize, usize)]) -> (Cuts, Body) {
        let places = joined(places.iter().map(|(at, long)| *at..at + long).collect());
        let (mut cuts, mut body) = (Cuts::default(), note(text));
        for (n, out) in (0..).zip(body.strings()) {
            *out = Rest::of(text, &[]).unwrap().without(&places).write(n, &mut cuts);
        }
        (cuts, body)
    }

    fn join(a: &(Cuts, Body), b: &(Cuts, Body)) -> (Cuts, Body) {
        let (mut cuts, mut body) = a.clone();
        cuts.join(&mut body, &b.0, &b.1);
        assert!(cuts.fit(&body));
        (cuts, body)
    }

    proptest! {
        #[test]
        fn cuts_join_in_any_order(places in prop::collection::vec(prop::collection::vec((0usize..40, 1usize..9), 0..5), 1..5)) {
            let written = "0123456789".repeat(5);
            let copies: Vec<_> = places.iter().map(|places| cut(&written, places)).collect();
            let expected = cut(&written, &places.concat());
            prop_assert_eq!(&copies.iter().fold(copies[0].clone(), |all, copy| join(&all, copy)), &expected);
            prop_assert_eq!(&copies.iter().rev().fold(copies[0].clone(), |all, copy| join(&all, copy)), &expected);
        }

        /// Only a computer that cheats makes these. Everybody has to end up with the same all the same.
        #[test]
        fn texts_that_differ_join_in_any_order(
            texts in prop::collection::vec(("[aäb]{3,5}", prop::collection::vec((0usize..5, 1usize..4), 0..2), 0i64..2), 3)
        ) {
            let made = |(text, places, made): &(String, Vec<(usize, usize)>, i64)| {
                let places: Vec<_> = places.iter().filter(|(at, long)| text.get(*at..at + long).is_some()).copied().collect();
                let (cuts, mut body) = cut(text, &places);
                let Body::Note(note) = &mut body else { panic!() };
                note.made = *made;
                (cuts, body)
            };
            let [a, b, c] = [0, 1, 2].map(|n| made(&texts[n]));
            prop_assert_eq!(join(&join(&a, &b), &c), join(&a, &join(&b, &c)));
            prop_assert_eq!(join(&a, &b), join(&b, &a));
            prop_assert_eq!(join(&a, &a), a);
        }

        #[test]
        fn nonsense_is_refused_and_never_a_panic(cuts in prop::collection::vec(any::<(u8, u32, u32)>(), 0..4)) {
            let cuts = Cuts(cuts.into_iter().map(|(n, a, b)| ((n % 3).into(), a, b)).collect());
            let (body, whole) = (note("köln [secret removed] ü"), (Cuts::default(), note("köln")));
            let (mut copy, mut clean) = (cuts.clone(), body.clone());
            copy.clean(&mut clean);
            if cuts.fit(&body) {
                prop_assert_eq!(join(&whole, &(cuts.clone(), body.clone())), join(&(cuts, body), &whole));
            }
        }
    }

    /// Such a place did not fit into the numbers any more, and all of the text was gone when a secret was cut out.
    #[test]
    fn a_text_longer_than_our_numbers_is_refused() {
        let body = note(&format!("{GONE}a"));
        let cut = |end: u32| Cuts(vec![(0, 0, end), (1, 0, end)]);
        assert!(cut(u32::MAX - 1).fit(&body) && !cut(u32::MAX).fit(&body));
    }

    #[test]
    fn what_differs_is_gone_from_both() {
        let (zero, both) =
            (Cuts::default(), join(&(Cuts::default(), note("my cat")), &(Cuts::default(), note("my cow"))));
        assert_eq!((text(&both.1), both.0.0.as_slice()), ("my c[secret removed]", &[(0, 4, 6), (1, 4, 6)][..]));
        assert_eq!(text(&join(&(zero.clone(), note("my cat")), &(zero, note("my cats"))).1), GONE);
    }

    #[test]
    fn a_secret_found_later_is_cut_and_the_places_stay_those_of_the_text_as_it_was_written() {
        let key = |n: u8| format!("ghp_{}", format!("Ab{n}").repeat(13));
        let whole = format!("first {} then {} end", key(1), key(2));
        // Another computer has already cut the first one.
        let (mut cuts, mut body) = cut(&whole, &[(6, 43)]);
        assert_eq!(text(&body), format!("first {GONE} then {} end", key(2)));
        cuts.clean(&mut body);
        assert_eq!(text(&body), format!("first {GONE} then {GONE} end"));
        let (mut at_once, mut other) = (Cuts::default(), note(&whole));
        at_once.clean(&mut other);
        assert_eq!((cuts, body), (at_once, other));
    }
}
