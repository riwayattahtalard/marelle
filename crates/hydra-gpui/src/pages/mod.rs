//! Pages, one module per route.

pub mod achievements;
pub mod bilan; // Dev-OS fork
pub mod captures; // Dev-OS fork
pub mod catalogue;
pub mod cleanup;
pub mod downloads;
pub mod health; // Dev-OS fork
pub mod home;
pub mod home_data;
pub mod leaderboards;
pub mod mods; // Dev-OS fork
pub mod notifications;
pub(crate) mod notifications_data;
pub mod organize; // Dev-OS fork
pub mod performance; // Dev-OS fork
pub mod profile;
pub mod recompilation;
// Dev-OS fork: the RecompLauncher catalog
pub mod catalogue_recomp;
pub mod find; // Dev-OS fork
pub mod home_finish;
pub mod home_free; // Dev-OS fork
pub mod home_go_on; // Dev-OS fork
pub mod home_recomp;
pub mod home_resume;
pub mod home_updates;
pub mod news; // Dev-OS fork
pub mod recomp_adopt;
pub mod recomp_catalog;
pub mod recomp_shelf;
pub mod recomp_withdrawn;
pub mod recomp_words;
pub mod settings;
pub mod shop;
pub mod tonight; // Dev-OS fork
pub mod voice; // Dev-OS fork
pub mod wishlist; // Dev-OS fork
