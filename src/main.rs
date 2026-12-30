//! 심플찾기 — 문서 안의 글을 컴퓨터 전체에서 찾는다. 창과 단추.
#![windows_subsystem = "windows"]

mod about;
mod draw;
mod pick;
mod settings;
mod update;
use draw::*;
use settings::Settings;
use simple_find::engine::{self, drives, Engine, Plan};
use simple_find::extract::Why;
use simple_find::lang::{self, english, t};
use simple_find::pdf;
use simple_find::search::{self, Hit, Kind, Order, Query, Scope};
use simple_find::store::{under, Snap};
use simple_find::tf;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use windows_sys::core::w;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Storage::FileSystem::FileTimeToLocalFileTime;
use windows_sys::Win32::System::DataExchange::*;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, LoadLibraryW};
use windows_sys::Win32::System::Memory::*;
use windows_sys::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
use windows_sys::Win32::System::Time::FileTimeToSystemTime;
use windows_sys::Win32::UI::Controls::{SetScrollInfo, SetWindowTheme, EM_SCROLLCARET, EM_SETRECT, EM_SETSEL};
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const WM_NEWS: u32 = WM_APP + 1;
const WM_FOUND: u32 = WM_APP + 2;
/// 하루 한 번 새 버전을 확인한 결과.
const WM_VERSION: u32 = WM_APP + 3;
/// 드라이브 이름을 다 읽음.
const WM_NAMES: u32 = WM_APP + 4;
const WM_STATE: u32 = WM_APP + 9;
const T_TYPE: usize = 1;
const T_REST: usize = 2;

#[derive(Clone, Copy, PartialEq)]
enum Btn { /** 드라이브 글자. 번호로 두면 드라이브를 꽂거나 뺄 때 다른 것을 가리킨다. */ Drive(char), Roots, Skips, Scope, Kinds, Order, Menu, Prev, Next }

struct Found { hits: Vec<Hit>, snap: Arc<Snap>, q: Query, ms: f64 }
static GEN: AtomicU64 = AtomicU64::new(0);
static FOUND: Mutex<Option<Found>> = Mutex::new(None);
static NAMES: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());
static NEWS: AtomicBool = AtomicBool::new(false);

struct App {
    h: HWND, edit: HWND, list: HWND, view: HWND,
    engine: Engine, set: Settings, f: Fonts, dpi: i32, dark: bool,
    scope: String, kinds: usize,
    hits: Vec<Hit>, snap: Arc<Snap>, q: Option<Query>, ms: f64,
    /// 못 읽은 문서를 보여 주는 중.
    unread: bool,
    sel: usize, top: i32, rounds: u64, last: Instant,
    marks: Vec<(usize, usize)>, mark: usize, region: (usize, usize), shown: String,
    btns: Vec<(RECT, Btn)>, hover: Option<Btn>, drag: bool, edit_proc: WNDPROC, brush: HBRUSH,
    news: Option<update::Release>,
    /// 달려 있는 드라이브와 붙인 이름, 맨 위 「찾을 곳」 줄에 놓은 것과 그 줄의 높이.
    drives: Vec<(String, String)>, bar: Vec<(RECT, Btn, String)>, bar_h: i32,
}
static mut APP: *mut App = null_mut();
#[allow(clippy::mut_from_ref)]
fn a() -> &'static mut App { unsafe { &mut *APP } }

/// 프로는 실행 파일 옆에 PDF 를 읽는 부품이 함께 있는 판이다.
fn app_name() -> &'static str { if pdf::on() { t("심플찾기 프로", "Simple Find Pro") } else { t("심플찾기 베이직", "Simple Find Basic") } }

/// 두 판은 `update.txt` 하나를 함께 쓰고, 저마다 제 파일만 받는다. 그래서 베이직은 새 버전으로 바꾸어도 베이직이다.
fn kit() -> update::App { update::App { text: if pdf::on() { include_str!("../release/app.txt") } else { include_str!("../release/basic.txt") }, key: include_str!("../release/key.pub"), version: env!("CARGO_PKG_VERSION") } }

/// 형식 고르기 — 이름과 `extract::KINDS` 의 비트.
fn kinds() -> Vec<(&'static str, u32)> {
    let mut v = vec![(t("모든 형식", "All types"), 0), (t("한글", "HWP"), 0b11), (t("워드", "Word"), 0b100), (t("파워포인트", "PowerPoint"), 0b1000), (t("엑셀", "Excel"), 0b10000), (t("글자 파일(txt·md)", "Text (txt, md)"), 0b1100000)];
    if pdf::on() { v.push(("PDF", 0b10000000)) }
    v
}
const ORDERS: [Order; 4] = [Order::Best, Order::New, Order::Many, Order::Name];
fn order_name(i: usize) -> &'static str { [t("맞는 순", "Best match"), t("최근 순", "Newest"), t("많이 나온 순", "Most hits"), t("이름 순", "Name")][i.min(3)] }

fn comma(n: usize) -> String { let s = n.to_string(); let mut o = String::new(); for (i, c) in s.chars().enumerate() { if i > 0 && (s.len() - i) % 3 == 0 { o.push(',') } o.push(c) } o }

/// 영어의 「1 hit」·「2,000 hits」.
fn some(n: usize, one: &str) -> String { format!("{} {one}{}", comma(n), if n == 1 { "" } else { "s" }) }
/// 모은 글의 크기. 적을 때 「0.0GB」로 나오지 않게 한다.
fn amount(b: u64) -> String { let m = b as f64 / 1048576.0; if m >= 1000.0 { format!("{:.1}GB", m / 1024.0) } else if m >= 1.0 { format!("{m:.0}MB") } else { format!("{}KB", b.div_ceil(1024)) } }

fn date(time: u64) -> String {
    unsafe {
        let f = FILETIME { dwLowDateTime: time as u32, dwHighDateTime: (time >> 32) as u32 };
        let (mut l, mut s) = (std::mem::zeroed(), std::mem::zeroed());
        FileTimeToLocalFileTime(&f, &mut l);
        FileTimeToSystemTime(&l, &mut s);
        format!("{}-{:02}-{:02}", s.wYear, s.wMonth, s.wDay)
    }
}

fn get_text(h: HWND) -> String {
    unsafe { let mut b = vec![0u16; GetWindowTextLengthW(h) as usize + 1]; let n = GetWindowTextW(h, b.as_mut_ptr(), b.len() as i32); String::from_utf16_lossy(&b[..n as usize]) }
}

fn copy(s: &str) {
    unsafe {
        if OpenClipboard(a().h) == 0 { return }
        EmptyClipboard();
        let u = wide(s);
        let g = GlobalAlloc(GMEM_MOVEABLE, u.len() * 2);
        std::ptr::copy_nonoverlapping(u.as_ptr(), GlobalLock(g) as *mut u16, u.len());
        GlobalUnlock(g);
        SetClipboardData(13, g);
        CloseClipboard();
    }
}

fn run(verb: &str, file: &str, args: &str) -> bool {
    unsafe { ShellExecuteW(a().h, wide(verb).as_ptr(), wide(file).as_ptr(), if args.is_empty() { null() } else { wide(args).as_ptr() }, null(), SW_SHOWNORMAL) as usize > 32 }
}

// ── 글을 보여 주는 창(RichEdit) ──
#[repr(C)]
struct CharFormat { size: u32, mask: u32, effects: u32, height: i32, offset: i32, color: u32, charset: u8, pitch: u8, face: [u16; 32], weight: u16, spacing: i16, back: u32, lcid: u32, reserved: u32, style: i16, kerning: u16, more: [u8; 4] }
#[repr(C)]
struct ParaFormat { size: u32, mask: u32, numbering: u16, effects: u16, start: i32, right: i32, offset: i32, align: u16, tabs: i16, tab: [i32; 32], before: i32, after: i32, line: i32, style: i16, rule: u8, level: u8, rest: [u16; 8] }
const EM_SETBKGNDCOLOR: u32 = WM_USER + 67;
const EM_SETCHARFORMAT: u32 = WM_USER + 68;
const EM_SETPARAFORMAT: u32 = WM_USER + 71;
const EM_EXSETSEL: u32 = WM_USER + 55;
const EM_EXLIMITTEXT: u32 = WM_USER + 53;

fn look(color: u32, back: Option<u32>, all: bool) {
    unsafe {
        let mut c: CharFormat = std::mem::zeroed();
        c.size = size_of::<CharFormat>() as u32;
        c.mask = 0x4000_0000 | if back.is_some() { 0x0400_0000 } else { 0 };
        c.color = bgr(color);
        c.back = bgr(back.unwrap_or(0));
        if all {
            c.mask |= 0x8000_0000 | 0x2000_0000 | 0x0400_0000;
            c.effects = 0x0400_0000; // 바탕색 없음
            c.height = 220;
            for (i, u) in "맑은 고딕".encode_utf16().enumerate() { c.face[i] = u }
        }
        SendMessageW(a().view, EM_SETCHARFORMAT, if all { 4 } else { 1 }, &c as *const _ as isize);
        if all {
            let mut p: ParaFormat = std::mem::zeroed();
            p.size = size_of::<ParaFormat>() as u32;
            (p.mask, p.after, p.line, p.rule) = (0x80 | 0x100, 60, 28, 5);
            SendMessageW(a().view, EM_SETPARAFORMAT, 0, &p as *const _ as isize);
        }
    }
}
fn select(from: usize, to: usize) { let r = [from as i32, to as i32]; unsafe { SendMessageW(a().view, EM_EXSETSEL, 0, r.as_ptr() as isize) }; }

/// 고른 문서의 글을 `mark` 번째 찾은 곳 앞뒤로 보여 준다. 긴 글은 그 둘레만 넣는다.
fn preview(new: bool) {
    let a = a();
    let Some(h) = a.hits.get(a.sel) else {
        a.marks.clear(); a.shown.clear();
        unsafe { SetWindowTextW(a.view, w!("")); InvalidateRect(a.h, null(), 0) };
        return;
    };
    let t = a.snap.text(&h.doc);
    if new {
        a.marks = match &a.q { Some(q) if h.kind != Kind::Name => q.marks(t, h.doc.pdf()), _ => vec![] };
        a.mark = a.marks.iter().position(|m| m.0 >= h.at).unwrap_or(0);
        a.shown = h.doc.low.clone();
    }
    let at = a.marks.get(a.mark).map_or(0, |m| m.0);
    unsafe {
        SendMessageW(a.view, WM_SETREDRAW, 0, 0);
        if new || at < a.region.0 || at >= a.region.1 {
            const REACH: usize = 24_000;
            // 되도록 문단 머리에서 시작한다. 아주 긴 문단이면 도중에서라도.
            let from = if at < REACH { 0 } else { (at - REACH..at - REACH / 2).find(|&i| t[i] == b'\n').map(|i| i + 1).or_else(|| (at - REACH..at).find(|&i| t[i] & 0xC0 != 0x80)).unwrap_or(at) };
            let to = if at + REACH >= t.len() { t.len() } else { t[at + REACH..].iter().position(|&b| b == b'\n').map_or(t.len(), |i| at + REACH + i) };
            let to = to.min(from + 400_000);
            a.region = (from, to);
            let s = String::from_utf8_lossy(&t[from..to]);
            let s = if t.is_empty() { h.doc.why.say().to_string() } else { s.replace('\n', "\r") };
            SetWindowTextW(a.view, wide(&s).as_ptr());
            let c = a.colors();
            look(if t.is_empty() { c.dim } else { c.text }, None, true);
            // 찾은 곳을 칠한다. RichEdit 는 UTF-16 으로 센다.
            let (mut u, mut p, mut n) = (0, from, 0);
            for &(x, y) in a.marks.iter().filter(|m| m.0 >= from && m.1 <= to) {
                u += units(&t[p..x]);
                let k = units(&t[x..y]);
                select(u, u + k);
                look(c.on_mark, Some(c.mark), false);
                (u, p, n) = (u + k, y, n + 1);
                if n >= 400 { break }
            }
        }
        let (mut u, mut k) = (0, 0);
        if let Some(&(x, y)) = a.marks.get(a.mark) { u = units(&t[a.region.0..x]); k = units(&t[x..y]) }
        // 찾은 곳이 가운데쯤 오게 먼저 뒤쪽을 보였다가 돌아온다.
        SendMessageW(a.view, EM_SETSEL as u32, usize::MAX, -1);
        select(u + 260, u + 260);
        SendMessageW(a.view, EM_SCROLLCARET as u32, 0, 0);
        select(u, u + k);
        SendMessageW(a.view, EM_SCROLLCARET as u32, 0, 0);
        SendMessageW(a.view, WM_SETREDRAW, 1, 0);
        InvalidateRect(a.view, null(), 1);
        InvalidateRect(a.h, null(), 0);
    }
}
fn units(b: &[u8]) -> usize { b.iter().map(|&b| if b & 0xC0 == 0x80 { 0 } else if b >= 0xF0 { 2 } else { 1 }).sum() }

impl App {
    fn colors(&self) -> &'static Colors { if self.dark { &DARK } else { &LIGHT } }
    fn s(&self, n: i32) -> i32 { n * self.dpi / 96 }
    fn client(&self) -> RECT { let mut r = rect(0, 0, 0, 0); unsafe { GetClientRect(self.h, &mut r) }; r }
    fn head(&self) -> i32 { self.bar_h + self.s(52) }
    fn foot(&self) -> i32 { self.s(26) }
    fn row(&self) -> i32 { self.s(76) }
    /// 목록과 글 사이.
    fn split(&self) -> i32 { let w = self.client().right; (w * if self.set.split > 0 { self.set.split } else { 480 } / 1000).clamp(self.s(240).min(w / 2), (w - self.s(240)).max(w / 2)) }

    /// 드라이브가 아닌 찾을 곳. 지금 빠져 있는 드라이브도 여기에 보인다.
    fn extra(&self) -> Vec<String> { self.set.plan.roots.iter().filter(|r| !self.drives.iter().any(|d| d.0.eq_ignore_ascii_case(r))).cloned().collect() }
    fn on(&self, d: char) -> bool { self.set.plan.roots.iter().any(|r| r.eq_ignore_ascii_case(&format!("{d}:\\"))) }

    /// 맨 위 줄 — 찾을 드라이브, 따로 찾을 폴더, 찾지 않을 폴더. 창이 좁으면 다음 줄로 넘긴다.
    fn lay_bar(&mut self) {
        let s = |n| n * self.dpi / 96;
        let right = self.client().right - s(10);
        let many = |name: &str, n: usize| if n > 0 { format!("{name} {n}") } else { name.into() };
        let mut v: Vec<(Btn, String)> = self.drives.iter().map(|(d, name)| (Btn::Drive(d.chars().next().unwrap_or('?')), format!("{} {}", d.trim_end_matches('\\'), short(name)).trim().to_string())).collect();
        v.push((Btn::Roots, many(t("따로 찾을 폴더", "Extra folders"), self.extra().len())));
        v.push((Btn::Skips, many(t("찾지 않을 폴더", "Folders to skip"), self.set.plan.skips.len())));
        let first = s(12) + width(t("찾을 곳", "Search in"), self.f.bold) + s(10);
        let (mut x, mut y, mut out) = (first, s(6), vec![]);
        for (b, text) in v {
            let w = width(&text, self.f.small) + s(38);
            if x + w > right && x > first { x = first; y += s(30) }
            out.push((rect(x, y, (x + w).min(right), y + s(26)), b, text));
            x += w + s(4);
        }
        self.bar = out;
        self.bar_h = y + s(32);
    }

    fn layout(&mut self) {
        self.lay_bar();
        let r = self.client();
        let (x, y, b) = (self.split(), self.head(), r.bottom - self.foot());
        let e = self.field();
        let k = self.s(9);
        unsafe {
            MoveWindow(self.edit, e.left + k, e.top + self.s(7), (e.right - e.left - k * 2).max(10), e.bottom - e.top - self.s(12), 1);
            MoveWindow(self.list, 0, y, x, b - y, 1);
            MoveWindow(self.view, x + self.s(6), y + self.s(34), r.right - x - self.s(6), b - y - self.s(34), 1);
            // 글이 창 가장자리에 붙지 않게.
            let mut q = rect(0, 0, 0, 0);
            GetClientRect(self.view, &mut q);
            let q = rect(self.s(14), self.s(8), q.right - self.s(10), q.bottom - self.s(4));
            SendMessageW(self.view, EM_SETRECT as u32, 0, &q as *const _ as isize);
            InvalidateRect(self.h, null(), 0);
        }
        self.clamp();
    }
    /// 찾을 말을 적는 곳. 단추들은 그 오른쪽.
    fn field(&self) -> RECT { let (r, y) = (self.client(), self.bar_h); rect(self.s(10), y + self.s(9), (r.right - self.s(400)).max(self.s(140)), y + self.s(43)) }

    fn clamp(&self) {
        let a = a();
        let mut r = rect(0, 0, 0, 0);
        unsafe { GetClientRect(self.list, &mut r) };
        let all = self.hits.len() as i64 * self.row() as i64;
        a.top = (a.top as i64).clamp(0, (all - r.bottom as i64).max(0)) as i32;
        let i = SCROLLINFO { cbSize: size_of::<SCROLLINFO>() as u32, fMask: SIF_ALL, nMin: 0, nMax: (all - 1).max(0) as i32, nPage: r.bottom.max(0) as u32, nPos: a.top, nTrackPos: 0 };
        unsafe { SetScrollInfo(self.list, SB_VERT, &i, 1); InvalidateRect(self.list, null(), 0) };
    }

    fn theme(&mut self) {
        self.dark = match self.set.theme.as_str() { "dark" => true, "light" => false, _ => system_dark() };
        let on = self.dark as i32;
        unsafe {
            DwmSetWindowAttribute(self.h, 20, &on as *const _ as _, 4);
            for h in [self.list, self.view] { SetWindowTheme(h, if self.dark { w!("DarkMode_Explorer") } else { w!("Explorer") }, null()); }
            DeleteObject(self.brush);
            self.brush = CreateSolidBrush(bgr(self.colors().card));
            SendMessageW(self.view, EM_SETBKGNDCOLOR, 0, bgr(self.colors().card) as isize);
            InvalidateRect(self.h, null(), 1);
            InvalidateRect(self.edit, null(), 1);
            InvalidateRect(self.list, null(), 1);
        }
        if !self.hits.is_empty() { preview(true) }
    }

    fn scope_name(&self) -> String {
        if self.scope.is_empty() { t("컴퓨터 전체", "Everywhere").into() } else if self.scope.len() <= 3 { self.scope.trim_end_matches('\\').to_string() } else { self.scope.rsplit('\\').next().unwrap_or("").into() }
    }

    /// 뒤에서 찾고, 끝나면 `WM_FOUND`.
    fn search(&mut self) {
        let mine = GEN.fetch_add(1, SeqCst) + 1;
        self.last = Instant::now();
        if self.unread { return self.show_unread() }
        let Some(q) = Query::new(&get_text(self.edit)) else {
            self.hits.clear(); self.snap = Default::default(); self.q = None; self.sel = 0; self.top = 0;
            self.clamp();
            return preview(true);
        };
        let (snap, scope, order, h) = (self.engine.snap(), Scope { dir: self.scope.to_lowercase(), kinds: kinds()[self.kinds].1 }, ORDERS[self.set.order.min(3)], self.h as usize);
        std::thread::spawn(move || {
            let now = Instant::now();
            if let Some(hits) = search::run(&snap, &q, &scope, order, &GEN, mine) {
                let mut f = FOUND.lock().unwrap_or_else(|e| e.into_inner());
                if GEN.load(SeqCst) == mine { *f = Some(Found { hits, snap, q, ms: now.elapsed().as_secs_f64() * 1e3 }); unsafe { PostMessageW(h as HWND, WM_FOUND, 0, 0) }; }
            }
        });
    }

    fn show_unread(&mut self) {
        let snap = self.engine.snap();
        let scope = Scope { dir: self.scope.to_lowercase(), kinds: kinds()[self.kinds].1 };
        let hits = snap.docs.iter().filter(|d| d.why != Why::Ok && scope.has(d)).map(|d| Hit { doc: d.clone(), kind: Kind::Name, at: 0, count: 0, named: false }).collect();
        self.take(hits, snap, None, 0.0);
    }

    fn take(&mut self, hits: Vec<Hit>, snap: Arc<Snap>, q: Option<Query>, ms: f64) {
        // 다시 찾은 것이면 보고 있던 문서를 그대로 둔다.
        let same = !self.shown.is_empty() && hits.iter().take(5000).position(|h| h.doc.low == self.shown).is_some_and(|i| { let k = i as i32 - self.sel as i32; self.sel = i; self.top += k * self.row(); true });
        if !same { self.sel = 0; self.top = 0 }
        (self.hits, self.snap, self.q, self.ms) = (hits, snap, q, ms);
        self.clamp();
        preview(true);
    }

    fn go(&mut self, i: i64) {
        if self.hits.is_empty() { return }
        let i = i.clamp(0, self.hits.len() as i64 - 1) as usize;
        let mut r = rect(0, 0, 0, 0);
        unsafe { GetClientRect(self.list, &mut r) };
        let y = i as i32 * self.row();
        if y < self.top { self.top = y } else if y + self.row() > self.top + r.bottom { self.top = y + self.row() - r.bottom }
        let new = i != self.sel;
        self.sel = i;
        self.clamp();
        if new { preview(true) }
    }

    fn step(&mut self, by: i64) {
        if self.marks.is_empty() { return }
        self.mark = (self.mark as i64 + by).rem_euclid(self.marks.len() as i64) as usize;
        preview(false);
    }

    fn open(&self, folder: bool) {
        let Some(h) = self.hits.get(self.sel) else { return };
        let p = &h.doc.path;
        let ok = if !std::path::Path::new(p).exists() { false } else if folder { run("open", "explorer.exe", &format!("/select,\"{p}\"")) } else { run("open", p, "") || run("openas", p, "") };
        if !ok { say(&tf!("파일을 열지 못했습니다. 옮겨졌거나 지워졌을 수 있습니다.\n\n{p}", "Could not open the file. It may have been moved or deleted.\n\n{p}")) }
    }

    fn set_scope(&mut self, dir: String) {
        if !dir.is_empty() {
            let low = dir.to_lowercase();
            if let Some(s) = self.set.plan.skips.iter().find(|s| under(&low, &s.to_lowercase())) {
                return say(&tf!("「{s}」은(는) 찾지 않을 폴더로 정해 두었습니다.\n맨 위의 「찾지 않을 폴더」에서 뺀 뒤에 찾을 수 있습니다.", "\"{s}\" is set to be skipped.\nRemove it in \"Folders to skip\" at the top first."));
            }
            if dir.len() > 3 {
                self.set.recent.retain(|r| !r.eq_ignore_ascii_case(&dir));
                self.set.recent.insert(0, dir.clone());
                self.set.recent.truncate(6);
            }
            // 아직 모으지 않은 곳이면 이제부터 모은다.
            if !self.set.plan.has(&low) { self.set.plan.roots.push(dir.clone()); self.engine.plan(self.set.plan.clone()); self.layout() }
            settings::save(&self.set);
        }
        self.scope = dir;
        self.top = 0;
        self.search();
        unsafe { InvalidateRect(self.h, null(), 0) };
    }

    /// 찾을 곳이 바뀌면 바로 모으기 시작한다. 넘어가는 단계는 없다.
    fn plan(&mut self, p: Plan) {
        self.set.plan = p;
        settings::save(&self.set);
        self.engine.plan(self.set.plan.clone());
        if !self.scope.is_empty() && !self.set.plan.has(&self.scope.to_lowercase()) { self.scope.clear() }
        self.shown.clear();
        self.layout();
        self.search();
    }
    /// 찾을 곳을 더하거나 뺀다. 뺄 때는 묻지 않는다. 원래 문서는 그대로이고 다시 켜면 다시 모은다.
    fn root(&mut self, dir: &str, on: bool) {
        let mut p = self.set.plan.clone();
        let name = dir.trim_end_matches('\\');
        if on {
            if self.drives.iter().any(|d| d.0 == dir) && engine::cloud(dir) && !sure(&tf!("{name} 은(는) 디스크가 아니라 프로그램이 보여 주는 드라이브입니다.\n구글 드라이브 같은 클라우드 드라이브라면 글을 모으는 동안 파일을 내려받습니다. 여기에서도 찾을까요?", "{name} is provided by a program, not by a disk.\nIf it is a cloud drive such as Google Drive, collecting its text will download files. Search it anyway?")) { return }
            p.roots.push(dir.into());
        } else {
            p.roots.retain(|r| !r.eq_ignore_ascii_case(dir));
        }
        self.plan(p);
    }
    /// 드라이브 이름은 느린 드라이브가 있을 수 있어 뒤에서 읽는다.
    fn names(&mut self) {
        if let Some(v) = fake() { self.drives = v; return self.layout() }
        self.drives = drives().into_iter().map(|d| { let n = self.drives.iter().find(|x| x.0 == d).map(|x| x.1.clone()).unwrap_or_default(); (d, n) }).collect();
        let (h, v) = (self.h as usize, self.drives.clone());
        std::thread::spawn(move || {
            let v = v.into_iter().map(|(d, _)| { let n = engine::label(&d); (d, n) }).collect::<Vec<_>>();
            NAMES.lock().unwrap_or_else(|e| e.into_inner()).extend(v);
            unsafe { PostMessageW(h as HWND, WM_NAMES, 0, 0) };
        });
    }

    fn title(&self) {
        let name = match &self.news { Some(r) => tf!("{} — 새 버전 {}", "{} — version {} available", app_name(), r.version), None => app_name().into() };
        unsafe { SetWindowTextW(self.h, wide(&name).as_ptr()); SendMessageW(self.edit, 0x1501, 1, wide(t("문서에 적힌 말을 적으세요", "Type words found in your documents")).as_ptr() as isize) };
    }
}

fn sure(s: &str) -> bool { unsafe { MessageBoxW(a().h, wide(s).as_ptr(), wide(app_name()).as_ptr(), MB_OKCANCEL | MB_ICONINFORMATION) == IDOK } }
/// 구글 드라이브처럼 이름이 길면 줄인다.
fn short(s: &str) -> String { if s.chars().count() > 12 { s.chars().take(11).chain(['…']).collect() } else { s.into() } }
fn say(s: &str) { unsafe { MessageBoxW(a().h, wide(s).as_ptr(), wide(app_name()).as_ptr(), MB_OK | MB_ICONINFORMATION) }; }

fn about_box() {
    let a = a();
    let what = tf!("문서 안의 글을 컴퓨터 전체에서 찾습니다. 문서와 찾은 말은 밖으로 보내지 않습니다.\r\n모아 둔 글이 있는 곳: {}", "Finds text inside documents across your computer. Your documents and searches never leave it.\r\nCollected text is kept in: {}", settings::dir().display());
    let base = t("cfb, zip, regex, rayon 등 공개 부품을 씁니다. 이름과 라이선스 전문은 같은 폴더의 THIRD-PARTY.txt에 있습니다.", "Uses open-source components such as cfb, zip, regex and rayon. Their names and full licenses are in THIRD-PARTY.txt in the same folder.");
    let parts = if pdf::on() {
        tf!("함께 든 부품\n\nPDFium 162.0.8230.0 — The PDFium Authors\nhttps://pdfium.googlesource.com/pdfium\nBSD 3-Clause 등. PDF의 글을 읽습니다. 고치지 않고 따로 된 파일(pdfium.dll)로 함께 넣었습니다. 전문은 같은 폴더의 pdfium-LICENSE.txt에 있습니다.\n\n{base}", "Included components\n\nPDFium 162.0.8230.0 — The PDFium Authors\nhttps://pdfium.googlesource.com/pdfium\nBSD 3-Clause and others. Reads the text in PDF files. Included unmodified as a separate file (pdfium.dll). The license texts are in pdfium-LICENSE.txt in the same folder.\n\n{base}")
    } else { tf!("함께 든 부품\n\n{base}", "Included components\n\n{base}") };
    let r = about::show(a.h, about::About { app: kit(), what: &what, license: include_str!("../LICENSE"), parts: &parts, saved: a.set.update.clone(), found: a.news.clone() });
    a.set.update = r.saved;
    a.news = r.found;
    settings::save(&a.set);
    a.title();
    if !r.replaced { return }
    match update::restart(&[]) {
        Ok(()) => unsafe { PostMessageW(a.h, WM_CLOSE, 0, 0); },
        Err(_) => unsafe { MessageBoxW(a.h, wide(t("새 버전으로 바꿨습니다. 프로그램을 닫았다가 다시 열어 주세요.", "Updated to the new version. Please close the program and open it again.")).as_ptr(), wide(app_name()).as_ptr(), MB_OK | MB_ICONINFORMATION); },
    }
}

fn system_dark() -> bool {
    use windows_sys::Win32::System::Registry::*;
    let (mut v, mut n) = (1u32, 4u32);
    unsafe { RegGetValueW(HKEY_CURRENT_USER, w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"), w!("AppsUseLightTheme"), RRF_RT_REG_DWORD, null_mut(), &mut v as *mut _ as _, &mut n) };
    v == 0
}

/// 단추 아래에 고를 것을 펼친다. 돌아오는 값은 고른 번호(1부터), 0 은 아무것도 고르지 않음.
fn menu(items: &[(String, bool)], at: &RECT) -> usize {
    unsafe {
        let m = CreatePopupMenu();
        for (i, (s, on)) in items.iter().enumerate() { if s.is_empty() { AppendMenuW(m, MF_SEPARATOR, 0, null()); } else { AppendMenuW(m, MF_STRING | if *on { MF_CHECKED } else { 0 }, i + 1, wide(&s.replace('&', "&&")).as_ptr()); } }
        let mut p = POINT { x: at.left, y: at.bottom };
        ClientToScreen(a().h, &mut p);
        let n = TrackPopupMenu(m, TPM_RETURNCMD, p.x, p.y, 0, a().h, null());
        DestroyMenu(m);
        n as usize
    }
}

fn press(b: Btn, r: RECT) {
    let a = a();
    match b {
        Btn::Drive(d) => a.root(&format!("{d}:\\"), !a.on(d)),
        Btn::Roots | Btn::Skips => {
            let skip = b == Btn::Skips;
            let list = if skip { a.set.plan.skips.clone() } else { a.extra() };
            let mut v: Vec<(String, bool)> = list.iter().map(|f| (f.clone(), true)).collect();
            if !v.is_empty() { v.push(Default::default()) }
            v.push((t("폴더 더하기…", "Add a folder…").into(), false));
            let n = menu(&v, &r);
            if n == 0 { return }
            if let Some(f) = list.get(n - 1) {
                if !skip { return a.root(f, false) }
                let mut p = a.set.plan.clone();
                p.skips.retain(|s| s != f);
                a.plan(p);
            } else if let Some(f) = pick::folder(a.h, if skip { t("찾지 않을 폴더", "Folder to skip") } else { t("찾을 폴더", "Folder to search") }) {
                if skip {
                    let mut p = a.set.plan.clone();
                    if !p.skips.iter().any(|s| s.eq_ignore_ascii_case(&f)) { p.skips.push(f); a.plan(p) }
                } else if a.set.plan.has(&f.to_lowercase()) { say(t("이미 찾는 곳에 들어 있습니다.", "This folder is already being searched.")) } else { a.root(&f, true) }
            }
        }
        Btn::Prev => a.step(-1),
        Btn::Next => a.step(1),
        Btn::Scope => {
            let mut v = vec![(t("컴퓨터 전체", "Everywhere").to_string(), String::new())];
            let no = t("  (아직 모으지 않음)", "  (not collected yet)");
            for d in drives() { let on = a.set.plan.has(&d.to_lowercase()); v.push((format!("{} {}{}", t("드라이브", "Drive"), d.trim_end_matches('\\'), if on { "" } else { no }), d)) }
            v.push(Default::default());
            for f in &a.set.recent { v.push((f.clone(), f.clone())) }
            v.push((t("폴더 고르기…", "Choose a folder…").into(), "?".into()));
            let n = menu(&v.iter().map(|(s, d)| (s.clone(), !s.is_empty() && d.eq_ignore_ascii_case(&a.scope))).collect::<Vec<_>>(), &r);
            if n == 0 { return }
            let d = v[n - 1].1.clone();
            if d != "?" { a.set_scope(d) } else if let Some(f) = pick::folder(a.h, t("이 폴더에서 찾기", "Search this folder")) { a.set_scope(f) }
        }
        Btn::Kinds => { let n = menu(&kinds().iter().enumerate().map(|(i, k)| (k.0.into(), i == a.kinds)).collect::<Vec<_>>(), &r); if n > 0 { a.kinds = n - 1; a.search() } }
        Btn::Order => { let n = menu(&(0..4).map(|i| (order_name(i).into(), i == a.set.order)).collect::<Vec<_>>(), &r); if n > 0 { a.set.order = n - 1; settings::save(&a.set); a.shown.clear(); a.search() } }
        Btn::Menu => {
            let about = match a.set.update.waiting(&kit()) { Some(v) => tf!("정보 — 새 버전 {v} 있음…", "About — version {v} available…"), None => t("정보…", "About…").into() };
            let n = menu(&[(t("지금 다시 살피기", "Check for changes now").into(), false), (t("못 읽은 문서 보기", "Show unreadable documents").into(), a.unread), Default::default(),
                (t("어두운 화면", "Dark").into(), a.dark), (t("밝은 화면", "Light").into(), !a.dark), (lang::other().0.into(), false), Default::default(), (about, false)], &r);
            match n {
                1 => a.engine.again(),
                2 => { a.unread = !a.unread; a.shown.clear(); a.search() }
                4 | 5 => { a.set.theme = if n == 4 { "dark" } else { "light" }.into(); settings::save(&a.set); a.theme() }
                6 => { a.set.lang = lang::other().1.into(); lang::set(&a.set.lang); settings::save(&a.set); a.title(); a.layout(); unsafe { InvalidateRect(a.h, null(), 1); InvalidateRect(a.list, null(), 1) }; }
                8 => about_box(),
                _ => {}
            }
        }
    }
    unsafe { InvalidateRect(a.h, null(), 0) };
}

fn paint(dc: HDC) {
    let a = a();
    let (r, c, s) = (a.client(), a.colors(), |n| a.s(n));
    let k = Canvas::new(dc, r);
    k.fill(r, c.back);
    let mut btns = Vec::new();
    // 맨 위 — 찾을 곳. 메뉴처럼 늘어놓고, 누르면 바로 켜지고 꺼진다.
    let one = DT_SINGLELINE | DT_VCENTER;
    k.fill(rect(0, 0, r.right, a.bar_h), c.card);
    k.fill(rect(0, a.bar_h, r.right, a.bar_h + 1), c.line);
    k.text(t("찾을 곳", "Search in"), rect(s(12), s(6), r.right, s(32)), a.f.bold, c.text, one);
    let none = a.set.plan.roots.is_empty();
    for (q, b, text) in &a.bar {
        if a.hover == Some(*b) { k.round(*q, s(6), c.hover, c.hover) }
        if let Btn::Drive(i) = b {
            let on = a.on(*i);
            let y = q.top + s(6);
            let e = rect(q.left + s(7), y, q.left + s(21), y + s(14));
            k.round(e, s(4), if on { c.blue } else { c.back }, if on || none { c.blue } else { c.dim });
            if on { k.text("✓", e, a.f.small, if a.dark { 0x101010 } else { 0xFFFFFF }, one | DT_CENTER) }
            k.text(text, rect(q.left + s(27), q.top, q.right, q.bottom), a.f.small, c.text, one | DT_END_ELLIPSIS);
        } else {
            k.text(text, rect(q.left + s(9), q.top, q.right - s(20), q.bottom), a.f.small, c.text, one | DT_END_ELLIPSIS);
            k.text("▾", rect(q.right - s(22), q.top, q.right - s(4), q.bottom), a.f.small, c.dim, one | DT_CENTER);
        }
        btns.push((*q, *b));
    }
    // 위 — 찾을 말, 찾을 곳, 형식, 차례, 메뉴
    let e = a.field();
    k.round(e, s(8), c.card, c.line);
    let mut x = e.right + s(8);
    let rest = r.right - s(10) - x - s(38);
    for (b, text, part) in [(Btn::Scope, a.scope_name(), 38), (Btn::Kinds, kinds()[a.kinds].0.to_string(), 31), (Btn::Order, order_name(a.set.order).to_string(), 31), (Btn::Menu, "☰".into(), 0)] {
        let q = rect(x, e.top, if part > 0 { x + rest * part / 100 - s(6) } else { r.right - s(10) }, e.bottom);
        let on = b == Btn::Scope && !a.scope.is_empty() || b == Btn::Kinds && a.kinds > 0;
        k.round(q, s(8), if a.hover == Some(b) { c.hover } else { c.card }, if on { c.blue } else { c.line });
        if part > 0 {
            k.text(&text, rect(q.left + s(9), q.top, q.right - s(20), q.bottom), a.f.small, if on { c.blue } else { c.text }, DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
            k.text("▾", rect(q.right - s(20), q.top, q.right - s(4), q.bottom), a.f.small, c.dim, DT_SINGLELINE | DT_VCENTER | DT_CENTER);
        } else { k.text(&text, q, a.f.body, c.text, DT_SINGLELINE | DT_VCENTER | DT_CENTER) }
        btns.push((q, b));
        x = q.right + s(6);
    }
    // 글 위 — 파일 이름과 몇 번째로 찾은 곳인지
    let (sx, hy, by) = (a.split(), a.head(), r.bottom - a.foot());
    k.fill(rect(sx, hy, r.right, by), c.card);
    k.fill(rect(sx, hy, sx + s(6), by), c.back);
    if let Some(h) = a.hits.get(a.sel) {
        let mut right = r.right - s(8);
        if !a.marks.is_empty() {
            for (b, g) in [(Btn::Next, "▶"), (Btn::Prev, "◀")] {
                let q = rect(right - s(28), hy + s(5), right, hy + s(31));
                k.round(q, s(6), if a.hover == Some(b) { c.hover } else { c.card }, c.line);
                k.text(g, q, a.f.small, c.text, DT_SINGLELINE | DT_VCENTER | DT_CENTER);
                btns.push((q, b));
                right = q.left - s(4);
            }
            let n = format!("{} / {}", comma(a.mark + 1), comma(a.marks.len()));
            let w = k.width(&n, a.f.small);
            k.text(&n, rect(right - w - s(6), hy, right - s(4), hy + s(36)), a.f.small, c.dim, DT_SINGLELINE | DT_VCENTER);
            right -= w + s(14);
        }
        k.text(h.doc.name(), rect(sx + s(20), hy, right, hy + s(36)), a.f.bold, c.text, DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
    }
    // 아래 — 결과와 모으는 형편
    k.fill(rect(0, by, r.right, by + 1), c.line);
    let p = a.engine.progress();
    let docs = a.engine.snap().docs.len();
    let left = if a.unread { if english() { some(a.hits.len(), "unreadable document") } else { format!("못 읽은 문서 {}개", comma(a.hits.len())) } }
        else if a.q.is_some() { if english() { format!("Found in {} · {:.2} s", some(a.hits.len(), "document"), a.ms / 1e3) } else { format!("{}개 문서에서 찾음 · {:.2}초", comma(a.hits.len()), a.ms / 1e3) } } else { String::new() };
    let right = if let Some(e) = &p.error { tf!("모아 둔 글을 쓰지 못했습니다: {e}", "Could not write the collected text: {e}") }
        else if p.looking { t("문서를 살피는 중…", "Looking for documents…").into() }
        else if p.busy { tf!("글을 모으는 중 {} / {}", "Collecting text {} / {}", comma(p.done), comma(p.all)) }
        else if docs > 0 { { let g = amount(p.bytes as u64); if english() { format!("{} · {g} of text", some(docs, "document")) } else { format!("문서 {}개 · 글 {g}", comma(docs)) } } } else { String::new() };
    let w = k.width(&right, a.f.small);
    k.text(&left, rect(s(12), by, r.right - w - s(30), r.bottom), a.f.small, c.dim, DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
    k.text(&right, rect(r.right - w - s(12), by, r.right, r.bottom), a.f.small, if p.error.is_some() { c.blue } else { c.dim }, DT_SINGLELINE | DT_VCENTER);
    a.btns = btns;
}

fn paint_list(h: HWND, dc: HDC) {
    let a = a();
    let mut r = rect(0, 0, 0, 0);
    unsafe { GetClientRect(h, &mut r) };
    let (c, s) = (a.colors(), |n| a.s(n));
    let k = Canvas::new(dc, r);
    k.fill(r, c.back);
    if a.hits.is_empty() {
        let text = if a.set.plan.roots.is_empty() { t("맨 위에서 찾을 드라이브를 누르세요.\n누르면 바로 문서의 글을 모으고, 모으는 동안에도 찾을 수 있습니다.\n\n모은 글은 이 컴퓨터에만 두고 밖으로 보내지 않습니다.", "Click the drives to search at the top.\nCollecting starts right away, and you can search meanwhile.\n\nCollected text stays on this computer.").to_string() }
            else if a.unread { t("못 읽은 문서가 없습니다.", "Every document was read.").into() }
            else if a.q.is_none() { t("문서에 적힌 말을 위에 적으면 바로 찾습니다.\n\n여러 낱말은 띄어서 적습니다.\n\"큰따옴표\"로 묶으면 적은 그대로만 찾습니다.\n폴더를 여기에 끌어 놓으면 그 폴더에서만 찾습니다.", "Type words found in your documents.\n\nSeparate several words with spaces.\nUse \"quotes\" for an exact phrase.\nDrop a folder here to search only there.").into() }
            else if a.engine.progress().busy { t("아직 찾지 못했습니다. 글을 모으는 중이라 뒤에 나올 수 있습니다.", "Nothing yet. Text is still being collected.").into() }
            else { t("찾은 문서가 없습니다.", "No documents found.").into() };
        k.text(&text, rect(s(24), s(36), r.right - s(16), r.bottom), a.f.body, c.dim, DT_WORDBREAK);
        return;
    }
    let row = a.row();
    for i in (a.top / row).max(0) as usize..a.hits.len().min(((a.top + r.bottom) / row + 1) as usize) {
        let (hit, y) = (&a.hits[i], i as i32 * row - a.top);
        if i == a.sel { k.fill(rect(0, y, r.right, y + row), c.pick) }
        k.fill(rect(s(12), y + row - 1, r.right - s(12), y + row), c.line);
        let (x, e) = (s(14), r.right - s(12));
        let n = if hit.count == 0 { date(hit.doc.time) } else if hit.kind == Kind::Words { tf!("낱말 따로 · {}", "words apart · {}", date(hit.doc.time)) } else { if english() { format!("{} · {}", some(hit.count as usize, "hit"), date(hit.doc.time)) } else { format!("{}곳 · {}", comma(hit.count as usize), date(hit.doc.time)) } };
        let n = if hit.doc.why == Why::Partial { format!("{} · {n}", t("일부만 읽음", "partly read")) } else { n };
        let w = k.width(&n, a.f.small);
        k.text(&n, rect(e - w, y + s(6), e, y + s(28)), a.f.small, c.dim, DT_SINGLELINE | DT_VCENTER);
        k.text(hit.doc.name(), rect(x, y + s(6), e - w - s(10), y + s(28)), a.f.bold, c.text, DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
        let text = a.snap.text(&hit.doc);
        let line = rect(x, y + s(28), e, y + s(50));
        if a.unread || text.is_empty() { k.text(hit.doc.why.say(), line, a.f.body, c.dim, DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS) } else {
            let (from, s) = search::around(text, hit.at, 48, 420);
            let marks = match &a.q { Some(q) if hit.kind != Kind::Name => q.marks(s.as_bytes(), hit.doc.pdf()), _ => vec![] };
            let one = s.replace('\n', " ");
            let cut = from > 0 && text[from - 1] != b'\n';
            let mut l = line;
            if cut { let w = k.width("…", a.f.body); k.text("…", l, a.f.body, c.dim, DT_SINGLELINE | DT_VCENTER); l.left += w }
            k.marked(&one, &marks, l, a.f.body, c, if hit.kind == Kind::Name { c.dim } else { c.text });
        }
        k.text(hit.doc.folder(), rect(x, y + s(50), e, y + s(70)), a.f.small, c.dim, DT_SINGLELINE | DT_VCENTER | DT_PATH_ELLIPSIS);
    }
}

fn point(lp: LPARAM) -> (i32, i32) { ((lp & 0xFFFF) as i16 as i32, (lp >> 16 & 0xFFFF) as i16 as i32) }

fn wheel(h: HWND, wp: WPARAM) { let d = (wp >> 16) as i16 as i32; a().top -= d * a().row() * 2 / 120 / if a().hits.len() < 4 { 2 } else { 1 }; a().clamp(); let _ = h; }

unsafe extern "system" fn list_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        WM_PAINT => { let mut p = std::mem::zeroed(); let dc = BeginPaint(h, &mut p); paint_list(h, dc); EndPaint(h, &p); 0 }
        WM_ERASEBKGND => 1,
        WM_MOUSEWHEEL => { wheel(h, wp); 0 }
        WM_VSCROLL => {
            let mut i = SCROLLINFO { cbSize: size_of::<SCROLLINFO>() as u32, fMask: SIF_ALL, ..std::mem::zeroed() };
            GetScrollInfo(h, SB_VERT, &mut i);
            let a = a();
            match (wp & 0xFFFF) as i32 { SB_LINEUP => a.top -= a.row(), SB_LINEDOWN => a.top += a.row(), SB_PAGEUP => a.top -= i.nPage as i32, SB_PAGEDOWN => a.top += i.nPage as i32, SB_THUMBTRACK | SB_THUMBPOSITION => a.top = i.nTrackPos, _ => {} }
            a.clamp();
            0
        }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
            let (x, y) = point(lp);
            SetFocus(a().edit);
            let i = (y + a().top) / a().row();
            if (i as usize) < a().hits.len() {
                a().go(i as i64);
                if m == WM_RBUTTONDOWN {
                    let mut p = POINT { x, y };
                    MapWindowPoints(h, a().h, &mut p, 1);
                    match menu(&[t("열기", "Open"), t("폴더 열기", "Open folder"), "", t("이 폴더에서만 찾기", "Search only this folder"), "", t("파일 경로 복사", "Copy path"), t("찾은 문단 복사", "Copy matching paragraph")].map(|s| (s.to_string(), false)), &rect(p.x, p.y, p.x, p.y)) {
                        1 => a().open(false),
                        2 => a().open(true),
                        4 => { let d = a().hits[a().sel].doc.folder().to_string(); a().set_scope(if d.len() == 2 { d + "\\" } else { d }) }
                        6 => copy(&a().hits[a().sel].doc.path),
                        7 => { let hit = &a().hits[a().sel]; let (_, s) = search::around(a().snap.text(&hit.doc), hit.at, 1 << 20, 1 << 20); copy(s.split('\n').next().unwrap_or("")) }
                        _ => {}
                    }
                }
            }
            0
        }
        WM_LBUTTONDBLCLK => { let i = (point(lp).1 + a().top) / a().row(); if (i as usize) < a().hits.len() { a().open(false) } 0 }
        WM_DROPFILES => SendMessageW(a().h, m, wp, lp),
        _ => DefWindowProcW(h, m, wp, lp),
    }
}

/// 글을 적는 곳에 있어도 화살표와 Enter 로 목록을 다룬다.
unsafe extern "system" fn edit_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
    if m == WM_KEYDOWN {
        let page = { let mut r = rect(0, 0, 0, 0); GetClientRect(a().list, &mut r); (r.bottom / a().row()).max(1) as i64 };
        let sel = a().sel as i64;
        match wp as u16 {
            VK_UP => { a().go(sel - 1); return 0 }
            VK_DOWN => { a().go(sel + 1); return 0 }
            VK_PRIOR => { a().go(sel - page); return 0 }
            VK_NEXT => { a().go(sel + page); return 0 }
            VK_RETURN => { a().open(ctrl); return 0 }
            _ => {}
        }
    }
    if m == WM_CHAR && matches!(wp, 1 | 10 | 13 | 27) { if wp == 1 { SendMessageW(h, EM_SETSEL as u32, 0, -1); } return 0 }
    if m == WM_MOUSEWHEEL { wheel(h, wp); return 0 }
    CallWindowProcW(a().edit_proc, h, m, wp, lp)
}

/// 어느 창에 있든 듣는 글쇠.
fn hot(m: &MSG) -> bool {
    if m.message != WM_KEYDOWN { return false }
    let (ctrl, shift) = unsafe { (GetKeyState(VK_CONTROL as i32) < 0, GetKeyState(VK_SHIFT as i32) < 0) };
    match m.wParam as u16 {
        VK_F3 => a().step(if shift { -1 } else { 1 }),
        VK_F5 => a().engine.again(),
        VK_ESCAPE => unsafe { a().unread = false; SetWindowTextW(a().edit, w!("")); SetFocus(a().edit); a().search() },
        0x46 | 0x4C if ctrl => unsafe { SetFocus(a().edit); SendMessageW(a().edit, EM_SETSEL as u32, 0, -1); },
        _ => return false,
    }
    true
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if APP.is_null() { return DefWindowProcW(h, m, wp, lp) }
    let a = a();
    match m {
        WM_PAINT => { let mut p = std::mem::zeroed(); let dc = BeginPaint(h, &mut p); paint(dc); EndPaint(h, &p); 0 }
        WM_ERASEBKGND => 1,
        WM_SIZE => {
            if wp as u32 == SIZE_MINIMIZED { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX); } else { a.layout() }
            0
        }
        WM_GETMINMAXINFO => { let i = &mut *(lp as *mut MINMAXINFO); i.ptMinTrackSize = POINT { x: a.s(680), y: a.s(360) }; 0 }
        WM_DPICHANGED => {
            a.dpi = (wp & 0xFFFF) as i32;
            std::mem::replace(&mut a.f, Fonts::new(a.dpi)).free();
            SendMessageW(a.edit, WM_SETFONT, a.f.big as usize, 1);
            let r = &*(lp as *const RECT);
            SetWindowPos(h, null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            a.layout();
            0
        }
        WM_SETFOCUS => { SetFocus(a.edit); 0 }
        // 드라이브를 꽂거나 뺐다.
        WM_DEVICECHANGE => { a.names(); a.layout(); 1 }
        // 이름만 채운다. 읽는 사이에 드라이브가 바뀌었거나 읽기가 두 번 겹쳤을 수 있어 목록은 바꾸지 않는다.
        WM_NAMES => {
            for (d, n) in std::mem::take(&mut *NAMES.lock().unwrap_or_else(|e| e.into_inner())) { if let Some(x) = a.drives.iter_mut().find(|x| x.0 == d) { x.1 = n } }
            a.layout();
            0
        }
        WM_COMMAND if lp as HWND == a.edit && (wp >> 16) as u32 == EN_CHANGE => { a.unread = false; a.shown.clear(); SetTimer(h, T_TYPE, 40, None); 0 }
        WM_TIMER => {
            KillTimer(h, wp);
            if wp == T_TYPE { a.search(); SetTimer(h, T_REST, 60_000, None); }
            // 한동안 찾지 않으면 쓰던 메모리를 윈도에 돌려준다. 다시 찾으면 저절로 올라온다.
            if wp == T_REST { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX); }
            0
        }
        WM_FOUND => {
            let f = FOUND.lock().unwrap_or_else(|e| e.into_inner()).take();
            if let Some(f) = f { a.take(f.hits, f.snap, Some(f.q), f.ms) }
            0
        }
        WM_NEWS => {
            NEWS.store(false, SeqCst);
            let r = a.engine.progress().rounds;
            if r != a.rounds && (a.q.is_some() || a.unread) && a.last.elapsed().as_millis() > 1200 { a.rounds = r; a.search() }
            let c = a.client();
            InvalidateRect(h, &rect(0, c.bottom - a.foot(), c.right, c.bottom), 0);
            if a.hits.is_empty() { InvalidateRect(a.list, null(), 0); }
            if !a.engine.progress().busy && r != a.rounds { a.rounds = r; if a.q.is_some() { a.search() } }
            0
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => { let c = a.colors(); SetTextColor(wp as HDC, bgr(c.text)); SetBkColor(wp as HDC, bgr(c.card)); a.brush as LRESULT }
        WM_MOUSEMOVE => {
            let (x, y) = point(lp);
            if a.drag { a.set.split = (x * 1000 / a.client().right.max(1)).clamp(150, 850); a.layout(); return 0 }
            let now = a.btns.iter().find(|b| inside(&b.0, x, y)).map(|b| b.1);
            if now != a.hover { a.hover = now; InvalidateRect(h, null(), 0); }
            TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 });
            let near = (x - a.split()).abs() < a.s(8) && y > a.head() && y < a.client().bottom - a.foot();
            SetCursor(LoadCursorW(null_mut(), if near { IDC_SIZEWE } else { IDC_ARROW }));
            0
        }
        0x02A3 => { a.hover = None; InvalidateRect(h, null(), 0); 0 } // WM_MOUSELEAVE
        WM_LBUTTONDOWN => {
            let (x, y) = point(lp);
            if let Some(&(r, b)) = a.btns.iter().find(|b| inside(&b.0, x, y)) { SetFocus(a.edit); press(b, r) } else if (x - a.split()).abs() < a.s(8) && y > a.head() { a.drag = true; SetCapture(h); } else { SetFocus(a.edit); }
            0
        }
        WM_LBUTTONUP | WM_CAPTURECHANGED => { if a.drag { a.drag = false; ReleaseCapture(); } 0 }
        WM_DROPFILES => {
            let mut b = [0u16; 32768];
            let n = DragQueryFileW(wp as HDROP, 0, b.as_mut_ptr(), b.len() as u32) as usize;
            DragFinish(wp as HDROP);
            let p = String::from_utf16_lossy(&b[..n]);
            let d = if std::path::Path::new(&p).is_dir() { p } else { p.rsplit_once('\\').map(|x| x.0.to_string()).unwrap_or_default() };
            if !d.is_empty() { a.set_scope(d) }
            0
        }
        WM_SETTINGCHANGE => { if a.set.theme.is_empty() && system_dark() != a.dark { a.theme() } 0 }
        WM_STATE => { state(wp); 0 }
        WM_VERSION => { if let Some(r) = about::daily_found() { a.set.update.learn(&r); settings::save(&a.set); a.news = r; a.title() } 0 }
        // 메뉴 단추를 누른 것과 같다. 시험이 메뉴를 열 때 쓴다.
        WM_COMMAND if wp == 107 && lp == 0 => { if let Some(&(r, b)) = a.btns.iter().find(|b| b.1 == Btn::Menu) { press(b, r) } 0 }
        WM_CLOSE => {
            engine::mark("받음");
            let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..std::mem::zeroed() };
            GetWindowPlacement(h, &mut p);
            let r = p.rcNormalPosition;
            a.set.window = vec![r.left, r.top, r.right - r.left, r.bottom - r.top, (p.showCmd == SW_SHOWMAXIMIZED as u32) as i32];
            settings::save(&a.set);
            ShowWindow(h, SW_HIDE);
            GEN.fetch_add(1, SeqCst);
            engine::mark("설정");
            a.engine.close();
            engine::mark("일꾼");
            DestroyWindow(h);
            engine::mark("창");
            0
        }
        WM_DESTROY => { PostQuitMessage(0); 0 }
        _ => DefWindowProcW(h, m, wp, lp),
    }
}

/// 이미 켜져 있는 같은 판의 창을 앞으로. 제목 뒤에 새 버전 안내가 붙어 있을 수 있다.
fn front() -> bool {
    let mut o = null_mut();
    loop {
        unsafe {
            o = FindWindowExW(null_mut(), o, w!("SimpleFindWindow"), null());
            if o.is_null() { return false }
            // 숨은 창은 닫히는 중이다.
            if IsWindowVisible(o) == 0 { continue }
            let mut b = [0u16; 200];
            let n = GetWindowTextW(o, b.as_mut_ptr(), 200) as usize;
            if String::from_utf16_lossy(&b[..n]).starts_with(app_name()) { ShowWindow(o, SW_RESTORE); SetForegroundWindow(o); return true }
        }
    }
}

/// 시험할 때만 — `drives.txt` 에 적은 드라이브를 달려 있는 것으로 친다. 사진에 이 컴퓨터의 드라이브 이름이 나오지 않게 한다.
fn fake() -> Option<Vec<(String, String)>> {
    std::env::var("SIMPLE_FIND_DATA").ok()?;
    Some(std::fs::read_to_string(settings::dir().join("drives.txt")).ok()?.lines().filter_map(|l| l.split_once('\t')).map(|(d, n)| (d.into(), n.into())).collect())
}

/// 시험할 때만 — 지금 형편을 적거나, 찾을 폴더를 시험 폴더로 바꾼다. 글은 적지 않는다.
fn state(cmd: usize) {
    if std::env::var("SIMPLE_FIND_DATA").is_err() { return }
    let a = a();
    let d = settings::dir();
    match cmd {
        1 => { let f = std::fs::read_to_string(d.join("scope.txt")).unwrap_or_default(); a.set_scope(f.trim().into()) }
        2 => { a.kinds = std::fs::read_to_string(d.join("kinds.txt")).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0); a.search() }
        3 => press(Btn::Next, rect(0, 0, 0, 0)),
        4 => { a.unread = !a.unread; a.shown.clear(); a.search() }
        5 => { let _ = std::fs::write(d.join("bar.txt"), a.bar.iter().map(|(r, b, s)| format!("{s}\t{}\t{}\t{}\n", matches!(b, Btn::Drive(i) if a.on(*i)), (r.left + r.right) / 2, (r.top + r.bottom) / 2)).collect::<String>()); }
        _ => {}
    }
    let p = a.engine.progress();
    let first = a.hits.get(a.sel).map(|h| format!("{}\t{:?}\t{}\t{}", h.doc.path, h.kind, h.count, h.doc.why as u8)).unwrap_or_default();
    let _ = std::fs::write(d.join("state.txt"), format!("{}\n{}\n{}\n{:.1}\n{} {}\n{}\n{}\n{}", a.hits.len(), a.engine.snap().docs.len(), p.busy, a.ms, a.mark, a.marks.len(), a.sel, a.scope, first));
}

fn main() {
    pdf::start();
    update::after(&mut std::env::args_os().skip(1).collect::<Vec<_>>());
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        // 모아 둔 글은 한 창만 쓴다. 이미 켜져 있으면 그 창을 앞으로. 베이직과 프로는 따로 켜진다.
        let mut only = null_mut();
        if std::env::var("SIMPLE_FIND_DATA").is_err() {
            lang::set(&settings::load().lang);
            let began = Instant::now();
            loop {
                only = windows_sys::Win32::System::Threading::CreateMutexW(null(), 0, if pdf::on() { w!("SimpleFind-pro") } else { w!("SimpleFind-one") });
                if GetLastError() != ERROR_ALREADY_EXISTS { break }
                CloseHandle(only);
                // 앞의 것이 닫히는 중이면 다 닫힐 때까지 기다렸다가 켠다.
                if front() || began.elapsed().as_secs() > 60 { return }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        }
        // 파일 하나가 엔진을 멈추어도 창에 알리지 않고 그 파일만 건너뛴다.
        std::panic::set_hook(Box::new(|p| if std::env::var("SIMPLE_FIND_DATA").is_ok() { if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(settings::dir().join("panic.txt")) { let _ = std::io::Write::write_all(&mut f, format!("{p}\n").as_bytes()); } }));
        LoadLibraryW(w!("Msftedit.dll"));
        let set = settings::load();
        lang::set(&set.lang);
        let inst = GetModuleHandleW(null());
        for (name, f, style) in [(w!("SimpleFindWindow"), proc as unsafe extern "system" fn(_, _, _, _) -> _, 0), (w!("SimpleFindList"), list_proc, CS_DBLCLKS)] {
            RegisterClassW(&WNDCLASSW { style, lpfnWndProc: Some(f), hInstance: inst, lpszClassName: name, hCursor: LoadCursorW(null_mut(), IDC_ARROW), hIcon: LoadIconW(inst, 1 as _), ..std::mem::zeroed() });
        }
        let (x, y, ww, hh) = match set.window[..] { [x, y, w, h, _] if w > 200 && h > 200 && !MonitorFromPoint(POINT { x: x + 60, y: y + 20 }, MONITOR_DEFAULTTONULL).is_null() => (x, y, w, h), _ => (CW_USEDEFAULT, CW_USEDEFAULT, 0, 0) };
        let h = CreateWindowExW(WS_EX_ACCEPTFILES, w!("SimpleFindWindow"), w!(""), WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, x, y, ww, hh, null_mut(), null_mut(), inst, null());
        let dpi = GetDpiForWindow(h) as i32;
        if ww == 0 { SetWindowPos(h, null_mut(), 0, 0, 1180 * dpi / 96, 760 * dpi / 96, SWP_NOMOVE | SWP_NOZORDER); }
        let kid = |class, style: u32, ex| CreateWindowExW(ex, class, w!(""), WS_CHILD | WS_VISIBLE | style, 0, 0, 10, 10, h, null_mut(), inst, null());
        let edit = kid(w!("EDIT"), ES_AUTOHSCROLL as u32, 0);
        let list = kid(w!("SimpleFindList"), WS_VSCROLL, 0);
        let view = kid(w!("RICHEDIT50W"), WS_VSCROLL | (ES_MULTILINE | ES_READONLY | ES_NOHIDESEL) as u32, 0);
        SendMessageW(view, EM_EXLIMITTEXT, 0, 8 << 20);
        let hh = h as usize;
        // 알림이 쌓이지 않게 하나씩만 보낸다.
        let engine = Engine::start(settings::dir(), Box::new(move || if !NEWS.swap(true, SeqCst) { PostMessageW(hh as HWND, WM_NEWS, 0, 0); }));
        let f = Fonts::new(dpi);
        SendMessageW(edit, WM_SETFONT, f.big as usize, 1);
        let old = SetWindowLongPtrW(edit, GWLP_WNDPROC, edit_proc as *const () as isize);
        let max = set.window.get(4) == Some(&1);
        APP = Box::into_raw(Box::new(App { h, edit, list, view, engine, set, f, dpi, dark: true, scope: String::new(), kinds: 0, hits: vec![], snap: Default::default(), q: None, ms: 0.0, unread: false, sel: 0, top: 0, rounds: 0, last: Instant::now(),
            marks: vec![], mark: 0, region: (0, 0), shown: String::new(), btns: vec![], hover: None, drag: false, edit_proc: std::mem::transmute::<isize, WNDPROC>(old), brush: null_mut(), news: None, drives: drives().into_iter().map(|d| (d, String::new())).collect(), bar: vec![], bar_h: 0 }));
        let a = a();
        a.title();
        a.theme();
        a.layout();
        ShowWindow(h, if max { SW_SHOWMAXIMIZED } else { SW_SHOWNORMAL });
        SetFocus(edit);
        kit().clean();
        // 시험으로 켰으면 시험용 릴리스 폴더가 있을 때만 확인한다.
        if a.set.update.due(std::env::var_os("SIMPLE_FIND_DATA").is_some()) { about::daily(kit(), h, WM_VERSION) }
        a.names();
        if !a.set.plan.roots.is_empty() { a.engine.plan(a.set.plan.clone()) }
        let mut m: MSG = std::mem::zeroed();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            if hot(&m) { continue }
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        // 저장은 모두 끝났다. 다시 켤 수 있게 자리를 내주고 바로 끝낸다. 보통으로 끝내면 컴퓨터가 바쁠 때 스레드를 정리하느라 몇 초씩 남는다.
        if !only.is_null() { CloseHandle(only); }
        engine::mark("끝냄");
        windows_sys::Win32::System::Threading::TerminateProcess(windows_sys::Win32::System::Threading::GetCurrentProcess(), 0);
    }
}
