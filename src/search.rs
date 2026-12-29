//! 찾기. 모아 둔 본문을 모든 코어로 훑는다.

use crate::store::{under, Doc, Snap};
use memchr::memmem::Finder;
use regex::bytes::{Regex, RegexBuilder};
use rayon::prelude::*;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::Arc;
use unicode_normalization::UnicodeNormalization;

/// 대소문자가 있는 글자가 들면 가리지 않고 찾는다.
enum Way { Plain(Finder<'static>, usize), Fold(Regex) }

/// 찾는 말 하나. PDF 는 줄마다 끊겨 있어 낱말 가운데서 줄이 바뀌어도 찾는다.
struct One { way: Way, pdf: Option<Regex> }

impl One {
    fn new(s: &str) -> Option<One> {
        let make = |p: &str| RegexBuilder::new(p).case_insensitive(s.chars().any(cased)).build().ok();
        let way = if s.chars().any(cased) { Way::Fold(make(&regex::escape(s))?) } else { Way::Plain(Finder::new(s).into_owned(), s.len()) };
        let loose = || s.chars().map(|c| if c == ' ' { "[ \\n]".into() } else { regex::escape(c.encode_utf8(&mut [0; 4])) }).collect::<Vec<_>>().join("\\n?").replace("\\n?[ \\n]\\n?", "[ \\n]");
        let pdf = if crate::pdf::on() { Some(make(&loose())?) } else { None };
        Some(One { way, pdf })
    }
    fn way(&self, pdf: bool) -> Result<(&Finder<'static>, usize), &Regex> { match (&self.way, &self.pdf) { (_, Some(r)) if pdf => Err(r), (Way::Fold(r), _) => Err(r), (Way::Plain(f, n), _) => Ok((f, *n)) } }
    fn first(&self, t: &[u8], pdf: bool) -> Option<usize> { match self.way(pdf) { Ok((f, _)) => f.find(t), Err(r) => r.find(t).map(|m| m.start()) } }
    fn count(&self, t: &[u8], pdf: bool) -> usize { match self.way(pdf) { Ok((f, _)) => f.find_iter(t).count(), Err(r) => r.find_iter(t).count() } }
    fn all(&self, t: &[u8], pdf: bool) -> Vec<(usize, usize)> { match self.way(pdf) { Ok((f, n)) => f.find_iter(t).map(|i| (i, i + n)).collect(), Err(r) => r.find_iter(t).map(|m| (m.start(), m.end())).collect() } }
}
fn cased(c: char) -> bool { c.is_lowercase() || c.is_uppercase() }

pub struct Query { whole: One, words: Vec<One>, low: Vec<String>, first: Option<String> }

fn initial(c: char) -> char {
    const CHO: [char; 19] = ['ㄱ', 'ㄲ', 'ㄴ', 'ㄷ', 'ㄸ', 'ㄹ', 'ㅁ', 'ㅂ', 'ㅃ', 'ㅅ', 'ㅆ', 'ㅇ', 'ㅈ', 'ㅉ', 'ㅊ', 'ㅋ', 'ㅌ', 'ㅍ', 'ㅎ'];
    match c { '가'..='힣' => CHO[(c as usize - 0xAC00) / 588], c => c }
}
fn is_jamo(c: char) -> bool { ('ㄱ'..='ㅎ').contains(&c) }

impl Query {
    /// `"…"` 로 묶으면 적은 그대로만 찾는다.
    pub fn new(s: &str) -> Option<Query> {
        let s: String = s.nfc().collect();
        let mut s = s.split_whitespace().collect::<Vec<_>>().join(" ");
        let exact = s.len() > 2 && s.starts_with('"') && s.ends_with('"');
        if exact { s = s[1..s.len() - 1].trim().into() }
        let bare: String = s.chars().filter(|c| *c != ' ').collect();
        let first = (!exact && !bare.is_empty() && bare.chars().all(is_jamo)).then_some(bare);
        // 치는 도중의 「조ㅈ」에서 낱자를 빼고 찾는다.
        if first.is_none() && !exact { while s.ends_with(is_jamo) { s.pop(); } s.truncate(s.trim_end().len()) }
        if s.is_empty() { return None }
        let parts: Vec<&str> = if exact { vec![&s] } else { s.split(' ').collect() };
        let words = if parts.len() > 1 { parts.iter().map(|w| One::new(w)).collect::<Option<_>>()? } else { vec![] };
        Some(Query { whole: One::new(&s)?, words, low: parts.iter().map(|w| w.to_lowercase()).collect(), first })
    }

    fn named(&self, d: &Doc) -> bool {
        let n = &d.low[d.low.rfind('\\').map_or(0, |i| i + 1)..];
        if let Some(f) = &self.first { return n.chars().filter(|c| *c != ' ').map(initial).collect::<String>().contains(f.as_str()) }
        self.low.iter().all(|w| n.contains(w.as_str()))
    }

    /// 화면에 표시할 곳. 적은 그대로가 없으면 낱말마다.
    pub fn marks(&self, t: &[u8], pdf: bool) -> Vec<(usize, usize)> {
        let v = self.whole.all(t, pdf);
        if !v.is_empty() || self.words.is_empty() { return v }
        let mut v: Vec<_> = self.words.iter().flat_map(|w| w.all(t, pdf)).collect();
        v.sort_unstable();
        v.dedup_by(|b, a| b.0 < a.1);
        v
    }
}

/// 숫자가 작을수록 앞에 놓는다.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Kind { Whole, Words, Name }

pub struct Hit { pub doc: Arc<Doc>, pub kind: Kind, pub at: usize, pub count: usize, pub named: bool }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Order { Best, New, Name, Many }

#[derive(Clone, Default)]
pub struct Scope { /** 소문자 경로. 비면 모두 */ pub dir: String, /** 형식의 번호를 비트로. 0 이면 모두 */ pub kinds: u32 }

impl Scope {
    pub fn has(&self, d: &Doc) -> bool {
        (self.dir.is_empty() || under(&d.low, &self.dir)) && (self.kinds == 0 || crate::extract::kind(d.name()).is_some_and(|k| self.kinds >> k & 1 == 1))
    }
}

/// `now` 가 `mine` 에서 바뀌면 새로 찾기 시작한 것이므로 그만둔다.
pub fn run(snap: &Snap, q: &Query, scope: &Scope, order: Order, now: &AtomicU64, mine: u64) -> Option<Vec<Hit>> {
    let mut v: Vec<Hit> = snap.docs.par_iter().with_max_len(64).filter_map(|d| {
        if now.load(Relaxed) != mine || !scope.has(d) { return None }
        let (t, named, pdf) = (snap.text(d), q.named(d), d.pdf());
        let hit = |kind, at, count| Some(Hit { doc: d.clone(), kind, at, count, named });
        if q.first.is_none() {
            if let Some(at) = q.whole.first(t, pdf) { return hit(Kind::Whole, at, q.whole.count(t, pdf)) }
            if !q.words.is_empty() && q.words.iter().all(|w| w.first(t, pdf).is_some()) {
                // 가장 드문 낱말이 있는 곳을 보여 준다.
                let (n, w) = q.words.iter().map(|w| (w.count(t, pdf), w)).min_by_key(|x| x.0)?;
                return hit(Kind::Words, w.first(t, pdf)?, n);
            }
        }
        if named { hit(Kind::Name, 0, 0) } else { None }
    }).collect();
    if now.load(Relaxed) != mine { return None }
    let new = |a: &Hit, b: &Hit| b.doc.time.cmp(&a.doc.time).then_with(|| a.doc.low.cmp(&b.doc.low));
    match order {
        Order::Best => v.par_sort_unstable_by(|a, b| a.kind.cmp(&b.kind).then_with(|| new(a, b))),
        Order::New => v.par_sort_unstable_by(new),
        Order::Name => v.par_sort_unstable_by(|a, b| a.doc.name().to_lowercase().cmp(&b.doc.name().to_lowercase()).then_with(|| new(a, b))),
        Order::Many => v.par_sort_unstable_by(|a, b| b.count.cmp(&a.count).then_with(|| new(a, b))),
    }
    Some(v)
}

/// 찾은 곳의 앞뒤 문장과, 그 안에서 표시할 곳.
pub fn around(t: &[u8], at: usize, before: usize, after: usize) -> (usize, String) {
    let edge = |mut i: usize| { while i < t.len() && t[i] & 0xC0 == 0x80 { i += 1 } i.min(t.len()) };
    let at = at.min(t.len());
    let line = t[..at].iter().rposition(|&b| b == b'\n').map_or(0, |i| i + 1);
    let a = edge(line.max(at.saturating_sub(before)));
    let b = edge((at + after).min(t.len()));
    (a, String::from_utf8_lossy(&t[a..b]).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn n(q: &str, t: &str) -> usize { Query::new(q).unwrap().marks(t.as_bytes(), false).len() }
    #[test] fn finds() {
        assert_eq!(n("조조", "조조는 조조였다"), 2); assert_eq!(n("word", "WORD Word"), 2); assert_eq!(n("조조ㄱ", "조조"), 1);
        assert_eq!(n("말 조조", "조조가 말했다"), 2); assert_eq!(n("\"말 조조\"", "조조가 말했다"), 0); assert_eq!(n("a.c", "abc a.c"), 1);
        assert!(Query::new("  ").is_none()); assert!(Query::new("ㄱㅇㅅ").unwrap().first.is_some());
    }
    #[test] fn cut() { let t = "첫 문단\n둘째 조조 문단\n셋째"; let at = t.find("조조").unwrap(); let (a, s) = around(t.as_bytes(), at, 100, 13); assert!(t[a..].starts_with("둘째")); assert_eq!(s, "둘째 조조 문단") }
    #[test] fn inside() { assert!(under(r"c:\가\나.hwp", r"c:\가")); assert!(under(r"c:\가", r"c:\")); assert!(!under(r"c:\가나\다", r"c:\가")) }
}
