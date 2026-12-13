//! The crate's one test harness (bmo-chat's docs/conventions.md, 「Rust builds」): each file of tests a module
//! of it, sharing the process.

mod support;

mod attachments;
mod console;
mod declared;
mod events;
mod keys;
mod notices;
mod openapi;
mod reports;
mod repository;
mod retry;
mod road;
mod store;
mod thread;
