// Release builds on Windows would open a console window; this hides it.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    tuxforge_gui_lib::run()
}
