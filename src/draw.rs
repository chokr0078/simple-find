//! 색·글꼴·글자 그리기.

use windows_sys::core::w;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;

/// 0xRRGGBB
pub struct Colors { pub back: u32, pub card: u32, pub hover: u32, pub pick: u32, pub line: u32, pub text: u32, pub dim: u32, pub blue: u32, pub mark: u32, pub on_mark: u32 }
pub const DARK: Colors = Colors { back: 0x202020, card: 0x2D2D2D, hover: 0x3D3D3D, pick: 0x24445C, line: 0x3A3A3A, text: 0xF2F2F2, dim: 0xA8A8A8, blue: 0x60CDFF, mark: 0x6B5200, on_mark: 0xFFE9A8 };
pub const LIGHT: Colors = Colors { back: 0xF7F7F7, card: 0xFFFFFF, hover: 0xE8E8E8, pick: 0xD5E8F8, line: 0xDADADA, text: 0x1B1B1B, dim: 0x666666, blue: 0x005FB8, mark: 0xFFE58A, on_mark: 0x1B1B1B };

pub fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }
pub const fn bgr(c: u32) -> COLORREF { (c & 0xFF) << 16 | c & 0xFF00 | c >> 16 }
pub fn rect(l: i32, t: i32, r: i32, b: i32) -> RECT { RECT { left: l, top: t, right: r, bottom: b } }
pub fn inside(r: &RECT, x: i32, y: i32) -> bool { x >= r.left && x < r.right && y >= r.top && y < r.bottom }

#[derive(Clone, Copy)]
pub struct Fonts { pub body: HFONT, pub bold: HFONT, pub small: HFONT, pub big: HFONT }
impl Fonts {
    pub fn new(dpi: i32) -> Fonts {
        let make = |size: i32, weight| unsafe { CreateFontW(-(size * dpi / 96), 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET as u32, 0, 0, CLEARTYPE_QUALITY as u32, 0, w!("맑은 고딕")) };
        Fonts { body: make(14, 400), bold: make(14, 700), small: make(12, 400), big: make(17, 400) }
    }
    pub fn free(self) { for f in [self.body, self.bold, self.small, self.big] { unsafe { DeleteObject(f) }; } }
}

/// 그리기 전에 글의 폭만 잰다.
pub fn width(s: &str, f: HFONT) -> i32 {
    let u: Vec<u16> = s.encode_utf16().collect();
    let mut z = SIZE { cx: 0, cy: 0 };
    unsafe { let dc = GetDC(std::ptr::null_mut()); let old = SelectObject(dc, f); GetTextExtentPoint32W(dc, u.as_ptr(), u.len() as i32, &mut z); SelectObject(dc, old); ReleaseDC(std::ptr::null_mut(), dc); }
    z.cx
}

/// 깜빡이지 않게 그림에 먼저 그리고 한 번에 옮긴다.
pub struct Canvas { pub dc: HDC, to: HDC, bmp: HBITMAP, old: HGDIOBJ, r: RECT }
impl Canvas {
    pub fn new(to: HDC, r: RECT) -> Canvas {
        unsafe {
            let dc = CreateCompatibleDC(to);
            let bmp = CreateCompatibleBitmap(to, r.right.max(1), r.bottom.max(1));
            let old = SelectObject(dc, bmp);
            SetBkMode(dc, TRANSPARENT as i32);
            Canvas { dc, to, bmp, old, r }
        }
    }
    pub fn fill(&self, r: RECT, c: u32) { unsafe { SetDCBrushColor(self.dc, bgr(c)); FillRect(self.dc, &r, GetStockObject(DC_BRUSH)); } }
    pub fn round(&self, r: RECT, k: i32, c: u32, edge: u32) {
        unsafe {
            SelectObject(self.dc, GetStockObject(DC_BRUSH)); SelectObject(self.dc, GetStockObject(DC_PEN));
            SetDCBrushColor(self.dc, bgr(c)); SetDCPenColor(self.dc, bgr(edge));
            RoundRect(self.dc, r.left, r.top, r.right, r.bottom, k, k);
        }
    }
    pub fn text(&self, s: &str, mut r: RECT, f: HFONT, c: u32, how: DRAW_TEXT_FORMAT) {
        if s.is_empty() { return }
        let u: Vec<u16> = s.encode_utf16().collect();
        unsafe { SelectObject(self.dc, f); SetTextColor(self.dc, bgr(c)); DrawTextW(self.dc, u.as_ptr(), u.len() as i32, &mut r, how | DT_NOPREFIX); }
    }
    pub fn width(&self, s: &str, f: HFONT) -> i32 {
        let u: Vec<u16> = s.encode_utf16().collect();
        let mut z = SIZE { cx: 0, cy: 0 };
        unsafe { SelectObject(self.dc, f); GetTextExtentPoint32W(self.dc, u.as_ptr(), u.len() as i32, &mut z); }
        z.cx
    }
    /// 한 줄을 그리면서 `marks`(글자 위치)에 바탕색을 칠한다. 넘치는 것은 잘린다.
    pub fn marked(&self, s: &str, marks: &[(usize, usize)], r: RECT, f: HFONT, c: &Colors, ink: u32) {
        let (mut x, mut p) = (r.left, 0);
        let mut put = |t: &str, hit: bool| {
            if t.is_empty() || x >= r.right { return }
            let w = self.width(t, f);
            let q = rect(x, r.top, (x + w).min(r.right), r.bottom);
            if hit { self.fill(rect(q.left, q.top + 1, q.right, q.bottom - 1), c.mark) }
            self.text(t, q, f, if hit { c.on_mark } else { ink }, DT_SINGLELINE | DT_VCENTER | if x + w > r.right { DT_END_ELLIPSIS } else { 0 });
            x += w;
        };
        for &(a, b) in marks {
            if a < p || b > s.len() || !s.is_char_boundary(a) || !s.is_char_boundary(b) { continue }
            put(&s[p..a], false);
            put(&s[a..b], true);
            p = b;
        }
        put(&s[p..], false);
    }
}
impl Drop for Canvas {
    fn drop(&mut self) { unsafe { BitBlt(self.to, 0, 0, self.r.right, self.r.bottom, self.dc, 0, 0, SRCCOPY); SelectObject(self.dc, self.old); DeleteObject(self.bmp); DeleteDC(self.dc); } }
}
