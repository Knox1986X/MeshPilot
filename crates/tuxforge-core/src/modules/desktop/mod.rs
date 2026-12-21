//! Desktop modules: GNOME, KDE, XFCE, fonts, themes, keybindings, login screen
//! and wallpaper.

pub mod fonts;
pub mod gnome;
pub mod kde;
pub mod keybindings;
pub mod login_screen;
pub mod themes;
pub mod wallpaper;
pub mod xfce;

use crate::modules::traits::Module;

pub fn modules() -> Vec<Box<dyn Module>> {
    let mut all: Vec<Box<dyn Module>> = Vec::new();
    all.extend(gnome::modules());
    all.extend(kde::modules());
    all.extend(xfce::modules());
    all.extend(fonts::modules());
    all.extend(themes::modules());
    all.extend(keybindings::modules());
    all.extend(login_screen::modules());
    all.extend(wallpaper::modules());
    all
}
