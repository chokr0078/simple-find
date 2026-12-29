//! 심플찾기의 엔진 — 문서에서 본문을 뽑아 한 파일에 모아 두고, 색인 없이 통째로 훑어 찾는다.
#[macro_use]
pub mod lang;
pub mod pdf;
pub mod engine;
pub mod extract;
pub mod search;
pub mod store;
