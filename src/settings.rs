//! 설정과, 모아 둔 본문을 두는 곳.

use crate::update::Saved;
use simple_find::engine::Plan;
use std::path::PathBuf;

#[derive(Clone, Default)]
pub struct Settings { pub plan: Plan, pub recent: Vec<String>, pub lang: String, pub theme: String, pub window: Vec<i32>, pub split: i32, pub order: usize, pub update: Saved }

/// 시험은 `SIMPLE_FIND_DATA` 로 다른 폴더를 쓴다. 보통은 실행 파일 옆, 거기에 쓸 수 없으면 사용자 폴더.
pub fn dir() -> PathBuf {
    if let Ok(d) = std::env::var("SIMPLE_FIND_DATA") { return d.into() }
    if let Some(d) = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.join("SimpleFind-data"))) {
        let test = d.join("쓰기 시험");
        if std::fs::create_dir_all(&d).is_ok() && std::fs::write(&test, "").is_ok() { let _ = std::fs::remove_file(test); return d }
    }
    PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_default()).join(if simple_find::pdf::on() { "SimpleFind Pro" } else { "SimpleFind" })
}

pub fn load() -> Settings {
    let mut s = Settings::default();
    for l in std::fs::read_to_string(dir().join("settings.txt")).unwrap_or_default().lines() {
        let Some((k, v)) = l.split_once('=') else { continue };
        match k {
            "root" => s.plan.roots.push(v.into()), "skip" => s.plan.skips.push(v.into()), "recent" => s.recent.push(v.into()),
            "lang" => s.lang = v.into(), "theme" => s.theme = v.into(), "split" => s.split = v.parse().unwrap_or(0), "order" => s.order = v.parse().unwrap_or(0),
            "window" => s.window = v.split(',').filter_map(|n| n.parse().ok()).collect(),
            "새 버전 확인" => s.update.daily = v != "끔", "확인한 날" => s.update.checked = v.into(), "새 버전" => s.update.noticed = v.into(),
            _ => {}
        }
    }
    s
}

pub fn save(s: &Settings) {
    let mut o = String::new();
    for (k, v) in [("root", &s.plan.roots), ("skip", &s.plan.skips), ("recent", &s.recent)] { for p in v { o += &format!("{k}={p}\n") } }
    o += &format!("lang={}\ntheme={}\nsplit={}\norder={}\nwindow={}\n", s.lang, s.theme, s.split, s.order, s.window.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(","));
    let u = &s.update;
    o += &format!("새 버전 확인={}\n확인한 날={}\n새 버전={}\n", if u.daily { "켬" } else { "끔" }, u.checked, u.noticed);
    let (d, tmp) = (dir(), dir().join("settings.new"));
    let _ = std::fs::create_dir_all(&d);
    if std::fs::write(&tmp, o).is_ok() { let _ = std::fs::rename(tmp, d.join("settings.txt")); }
}
