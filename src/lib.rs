//! cfdns — Cloudflare hesaplarinda toplu DNS kaydi denetleme/degistirme araci.
//!
//! Modul sinirlari:
//! - `model`   : Cloudflare veri tipleri + normalizasyon yardimcilari
//! - `config`  : hesap profilleri (token / global key), dizinler
//! - `cf`      : Cloudflare REST API istemcisi (sayfalama, retry, rate-limit)
//! - `job`     : is tanimi (zone secimi, kosullar, aksiyonlar) — TOML
//! - `engine`  : plan uretme (dry-run), uygulama, rollback
//! - `journal` : degisiklik kaydi (JSONL + okunur log + run klasorleri)
//! - `query`   : salt okuma sorgulari (zones, zones --mx, records) + ornek is sablonu
//! - `tui`     : ratatui arayuzu

pub mod cf;
pub mod config;
pub mod engine;
pub mod job;
pub mod journal;
pub mod model;
pub mod query;
pub mod tui;
