//! 문서에서 글자만 뽑는다. 원본은 읽기만 한다.

use std::io::{Cursor, Read};
use unicode_normalization::{is_nfc, UnicodeNormalization};

/// 찾는 형식. pdf 는 프로에서만.
pub const KINDS: [&str; 8] = ["hwp", "hwpx", "docx", "pptx", "xlsx", "txt", "md", "pdf"];
/// 이보다 큰 파일은 읽지 않는다.
const BIG: u64 = 300 << 20;
const BIG_TEXT: u64 = 100 << 20;
/// 압축을 푼 한 조각의 한도.
const PART: u64 = 400 << 20;

/// 본문을 읽지 못한 이유. 파일에 숫자로 적으므로 차례를 바꾸지 않는다.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Why { Ok = 0, Locked = 1, Release = 2, Broken = 3, Old = 4, Big = 5, Denied = 6, Empty = 7, /** 글이 있으나 다 읽지 못함 */ Partial = 8, Stuck = 9 }

impl Why {
    pub fn from(n: u8) -> Why { [Why::Ok, Why::Locked, Why::Release, Why::Broken, Why::Old, Why::Big, Why::Denied, Why::Empty, Why::Partial, Why::Stuck].get(n as usize).copied().unwrap_or(Why::Broken) }
    pub fn say(self) -> &'static str {
        use crate::lang::t;
        match self {
            Why::Ok => "",
            Why::Locked => t("암호가 걸려 있어 읽지 못했습니다", "Password protected"),
            Why::Release => t("배포용 문서라 읽지 못했습니다", "Distribution-only document"),
            Why::Broken => t("파일이 깨졌거나 모르는 형식입니다", "Damaged or unknown format"),
            Why::Old => t("오래된 한글 형식이라 읽지 못했습니다", "Old HWP format"),
            Why::Big => t("파일이 너무 커서 읽지 않았습니다", "File is too large"),
            Why::Denied => t("파일을 열 수 없었습니다", "Could not open the file"),
            Why::Partial => t("글자 일부를 알아보지 못해 빠진 글이 있을 수 있습니다", "Some characters could not be read"),
            Why::Stuck => t("읽다가 멈추어 건너뛰었습니다", "Skipped because reading did not finish"),
            Why::Empty => t("글자가 없습니다(그림으로 된 문서일 수 있습니다)", "No text (may be scanned images)"),
        }
    }
}

pub fn kind(name: &str) -> Option<usize> {
    let e = name.rsplit_once('.')?.1;
    // 한글·워드가 여는 동안 만드는 임시 파일(~$…)은 뺀다.
    if name.starts_with("~$") { return None }
    KINDS.iter().position(|k| k.eq_ignore_ascii_case(e)).filter(|&k| KINDS[k] != "pdf" || crate::pdf::on())
}

pub fn too_big(kind: usize, size: u64) -> bool { size > if matches!(KINDS[kind], "txt" | "md") { BIG_TEXT } else { BIG } }

/// 문서의 글과 형편.
pub fn read(kind: usize, b: Vec<u8>) -> (String, Why) {
    if KINDS[kind] == "pdf" {
        let (s, why) = crate::pdf::read(&b);
        let s = tidy(&s);
        return if s.is_empty() && matches!(why, Why::Ok | Why::Partial) { (s, Why::Empty) } else { (s, why) };
    }
    match text(kind, b) { Ok(s) => (s, Why::Ok), Err(w) => (String::new(), w) }
}

/// 엔진이 멈추는 파일이 있어도 나머지를 계속한다.
fn text(kind: usize, b: Vec<u8>) -> Result<String, Why> {
    let r = std::panic::catch_unwind(|| match KINDS[kind] {
        "txt" | "md" => plain(&b),
        _ if b.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) => if KINDS[kind].starts_with("hwp") { hwp(b) } else { Err(Why::Locked) }, // 암호를 건 오피스 문서는 이 모양이다
        "hwp" if b.starts_with(b"HWP Document File") => Err(Why::Old),
        k => boxed(k, b),
    }).unwrap_or(Err(Why::Broken))?;
    let s = tidy(&r);
    if s.is_empty() { Err(Why::Empty) } else { Ok(s) }
}

/// 여러 칸의 빈칸을 하나로, 빈 문단은 없앤다. 찾는 말의 띄어쓰기와 맞게 하려는 것이다.
fn tidy(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    let mut gap = false;
    for c in s.chars() {
        match c {
            '\n' | '\r' | '\u{2028}' | '\u{2029}' | '\u{B}' | '\u{C}' => { gap = false; if !o.is_empty() && !o.ends_with('\n') { o.push('\n') } }
            '\u{200B}'..='\u{200D}' | '\u{FEFF}' | '\u{AD}' | '\u{2060}' => {}
            c if c.is_whitespace() || c.is_control() => gap = true,
            c => { if gap && !o.is_empty() && !o.ends_with('\n') { o.push(' ') } gap = false; o.push(c) }
        }
    }
    if o.ends_with('\n') { o.pop(); }
    if is_nfc(&o) { o } else { o.nfc().collect() }
}

fn plain(b: &[u8]) -> Result<String, Why> {
    if let Some((e, _)) = encoding_rs::Encoding::for_bom(b) { return Ok(e.decode(b).0.into_owned()) }
    if b[..b.len().min(4096)].contains(&0) { return Err(Why::Broken) }
    if let Ok(s) = std::str::from_utf8(b) { return Ok(s.into()) }
    let (s, _, bad) = encoding_rs::EUC_KR.decode(b);
    // 몇 글자만 깨졌으면 쓰고, 많이 깨졌으면 다른 나라 글자나 자료 파일로 본다.
    if bad && s.chars().filter(|&c| c == '\u{FFFD}').count() * 50 > s.chars().count() { return Err(Why::Broken) }
    Ok(s.into_owned())
}

fn hwp(b: Vec<u8>) -> Result<String, Why> {
    let bad = |_| Why::Broken;
    let mut c = cfb::CompoundFile::open(Cursor::new(b)).map_err(bad)?;
    let mut h = Vec::new();
    c.open_stream("/FileHeader").map_err(bad)?.read_to_end(&mut h).map_err(bad)?;
    let flag = u32::from_le_bytes(h.get(36..40).ok_or(Why::Broken)?.try_into().unwrap());
    if flag & 2 != 0 { return Err(Why::Locked) }
    if flag & 4 != 0 { return Err(Why::Release) }
    let mut s = String::new();
    for i in 0.. {
        let Ok(mut st) = c.open_stream(format!("/BodyText/Section{i}")) else { break };
        let mut raw = Vec::new();
        st.read_to_end(&mut raw).map_err(bad)?;
        // 끝이 잘린 파일도 풀린 데까지 쓴다.
        let data = if flag & 1 != 0 { let mut o = Vec::new(); let _ = flate2::read::DeflateDecoder::new(&raw[..]).take(PART).read_to_end(&mut o); o } else { raw };
        records(&data, &mut s);
    }
    Ok(s)
}

/// 문단 글자(67번 기록)만 모은다. 표·각주·머리말의 글도 같은 기록이다.
fn records(d: &[u8], s: &mut String) {
    let word = |p: usize| d.get(p..p + 4).map(|x| u32::from_le_bytes(x.try_into().unwrap()));
    let mut p = 0;
    while let Some(v) = word(p) {
        p += 4;
        let (tag, mut n) = (v & 1023, (v >> 20) as usize);
        if n == 4095 { let Some(m) = word(p) else { break }; n = m as usize; p += 4 }
        let Some(body) = d.get(p..p.saturating_add(n)) else { break };
        if tag == 67 {
            let u: Vec<u16> = body.chunks_exact(2).map(|x| u16::from_le_bytes([x[0], x[1]])).collect();
            let (mut k, mut run) = (0, Vec::with_capacity(u.len()));
            while k < u.len() {
                match u[k] {
                    10 => { run.push(10); k += 1 }
                    0 | 13 | 24..=31 => { run.push(32); k += 1 }
                    9 => { run.push(32); k += 8 }
                    1..=8 | 11 | 12 | 14..=23 => k += 8, // 표·그림 같은 개체가 들어 있는 곳
                    x => { run.push(x); k += 1 }
                }
            }
            s.push_str(&String::from_utf16_lossy(&run));
            s.push('\n');
        }
        p += n;
    }
}

/// zip 안에 xml 이 든 문서 — hwpx·docx·pptx·xlsx.
fn boxed(kind: &str, b: Vec<u8>) -> Result<String, Why> {
    let mut z = zip::ZipArchive::new(Cursor::new(b)).map_err(|_| Why::Broken)?;
    let mut read = |n: &str| -> Option<String> { let mut v = Vec::new(); z.by_name(n).ok()?.take(PART).read_to_end(&mut v).ok()?; Some(String::from_utf8_lossy(&v).into_owned()) };
    if kind.starts_with("hwp") && read("META-INF/manifest.xml").is_some_and(|m| m.contains("encryption-data")) { return Err(Why::Locked) }
    let mut names: Vec<String> = z.file_names().filter(|n| n.ends_with(".xml") && match kind {
        "hwpx" | "hwp" => n.starts_with("Contents/section"),
        "docx" => ["word/document", "word/footnotes", "word/endnotes", "word/comments.", "word/header", "word/footer"].iter().any(|p| n.starts_with(p)),
        "pptx" => n.starts_with("ppt/slides/slide") || n.starts_with("ppt/notesSlides/notesSlide"),
        _ => *n == "xl/sharedStrings.xml" || n.starts_with("xl/worksheets/sheet"),
    }).map(Into::into).collect();
    if names.is_empty() { return Err(Why::Broken) }
    // slide10 이 slide2 뒤에 오게 길이부터 본다. 본문이 각주·머리말보다 앞이다.
    names.sort_by_key(|n| (n.contains("notes") || n.contains("header") || n.contains("footer") || n.contains("comments"), n.len(), n.clone()));
    let mut s = String::new();
    for n in names {
        let mut v = Vec::new();
        z.by_name(&n).map_err(|_| Why::Broken)?.take(PART).read_to_end(&mut v).map_err(|_| Why::Broken)?;
        xml(&String::from_utf8_lossy(&v), &mut s);
        s.push('\n');
    }
    Ok(s)
}

/// `<…:t>` 안의 글자만 모으고 문단이 끝나면 줄을 바꾼다.
fn xml(x: &str, s: &mut String) {
    let (mut inside, mut p) = (0usize, 0);
    while let Some(i) = x[p..].find('<').map(|i| i + p) {
        if inside > 0 { unescape(&x[p..i], s) }
        let Some(j) = x[i..].find('>').map(|j| j + i) else { return };
        let tag = &x[i + 1..j];
        let (end, tag) = match tag.strip_prefix('/') { Some(t) => (true, t), None => (false, tag) };
        let own = tag.ends_with('/');
        let name = tag.split([' ', '/', '\t', '\r', '\n']).next().unwrap_or("");
        match (name.rsplit(':').next().unwrap_or(""), end) {
            ("t", false) if !own => inside += 1,
            ("t", true) => inside = inside.saturating_sub(1),
            ("p" | "si" | "is" | "tr", true) | ("br" | "lineBreak" | "cr", false) => s.push('\n'),
            ("tab" | "nbSpace" | "fwSpace", false) => s.push(' '),
            _ => {}
        }
        p = j + 1;
    }
}

fn unescape(mut t: &str, s: &mut String) {
    while let Some(i) = t.find('&') {
        s.push_str(&t[..i]);
        t = &t[i..];
        let Some(j) = t.find(';').filter(|&j| j < 12) else { s.push('&'); t = &t[1..]; continue };
        let e = &t[1..j];
        let n = e.strip_prefix("#x").map(|h| u32::from_str_radix(h, 16).ok()).or_else(|| e.strip_prefix('#').map(|d| d.parse().ok())).flatten().and_then(char::from_u32);
        match (e, n) { ("amp", _) => s.push('&'), ("lt", _) => s.push('<'), ("gt", _) => s.push('>'), ("quot", _) => s.push('"'), ("apos", _) => s.push('\''), (_, Some(c)) => s.push(c), _ => s.push_str(&t[..=j]) }
        t = &t[j + 1..];
    }
    s.push_str(t)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn tidy_text() { assert_eq!(tidy("  가\u{a0}\u{3000} 나 \r\n\r\n 다\u{200b}라\t마 \n"), "가 나\n다라 마"); assert_eq!(tidy("\u{1100}\u{1161}"), "가") }
    #[test] fn plain_text() { assert_eq!(plain(&[0xB0, 0xA1, 0xB3, 0xAA]).unwrap(), "가나"); assert_eq!(plain(b"\xEF\xBB\xBF\xEA\xB0\x80").unwrap(), "가"); assert_eq!(plain(b"\xFF\xFE\x00\xAC").unwrap(), "가"); assert!(plain(b"a\0b").is_err()) }
    #[test] fn xml_text() { let mut s = String::new(); xml("<w:p><w:tbl/><w:t xml:space=\"preserve\">가 &amp; &#xB098;</w:t><w:tab/><w:t>다</w:t></w:p><w:p><w:t/>숨김<w:t>라<w:br/>마</w:t></w:p>", &mut s); assert_eq!(s, "가 & 나 다\n라\n마\n") }
    #[test] fn kinds() { assert_eq!(kind("a.HWP"), Some(0)); assert_eq!(kind("~$a.docx"), None); assert_eq!(kind("hwp"), None) }
}
