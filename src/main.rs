#![windows_subsystem = "windows"]
#![allow(unsafe_op_in_unsafe_fn)]

#[macro_use]
mod i18n;
mod favorites;
mod jump;
mod keys;
mod launcher;
mod providers;
mod search;
mod settings;
mod ui;

fn main() {
    ui::launch();
}
