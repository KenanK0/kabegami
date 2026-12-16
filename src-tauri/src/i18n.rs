//! The few texts the Rust side shows (tray menu, notifications), in French or English: the
//! language chosen in the settings, or else the system's. The pages have their own translations
//! and get the language from here.

use std::sync::atomic::{AtomicBool, Ordering};

static FRENCH: AtomicBool = AtomicBool::new(false);

/// Sets the language: `fr` or `en`, or `None` to follow the system.
pub fn set(choice: Option<&str>) {
    let french = match choice {
        Some(lang) => lang.starts_with("fr"),
        None => sys_locale::get_locale().is_some_and(|l| l.to_lowercase().starts_with("fr")),
    };
    FRENCH.store(french, Ordering::Relaxed);
}

fn french() -> bool {
    FRENCH.load(Ordering::Relaxed)
}

/// The language of the app's texts, for its pages too, which would otherwise follow WebView2's.
pub fn lang() -> &'static str {
    if french() { "fr" } else { "en" }
}

pub fn t(key: &str) -> &'static str {
    let (fr, en) = match key {
        "next" => ("Suivant", "Next"),
        "previous" => ("Précédent", "Previous"),
        "favourite" => ("Favori", "Favourite"),
        "ban" => ("Bannir ce fond", "Ban this wallpaper"),
        "info" => ("Voir sur Wallhaven", "View on Wallhaven"),
        "pause" => ("Pause", "Pause"),
        "download" => ("Télécharger maintenant", "Download now"),
        "open" => ("Ouvrir Kabegami", "Open Kabegami"),
        "palette" => ("Palette", "Palette"),
        "shortcut_taken" => (
            "Le raccourci de la palette est déjà pris par une autre app : changez-le dans les réglages.",
            "Another app already uses the palette's shortcut: change it in the settings.",
        ),
        "quit" => ("Quitter", "Quit"),
        "banned" => (
            "Banni : il ne reviendra plus.",
            "Banned: it will not come back.",
        ),
        "favourite_on" => ("Ajouté aux favoris.", "Added to favourites."),
        "favourite_off" => ("Retiré des favoris.", "Removed from favourites."),
        "fetch_started" => ("Téléchargement en cours…", "Downloading…"),
        "fetch_already" => (
            "Un téléchargement est déjà en cours.",
            "A download is already running.",
        ),
        "update_found" => (
            "Une mise à jour est disponible, dans les réglages :",
            "An update is available, in the settings:",
        ),
        "folder_missing" => (
            "Le dossier des fonds est introuvable :",
            "The wallpaper folder is out of reach:",
        ),
        "settings_recovered" => (
            "Le fichier de réglages était abîmé : Kabegami a repris les derniers réglages valides.",
            "The settings file was damaged: Kabegami went back to the last good settings.",
        ),
        "cannot_start" => ("Kabegami n'a pas pu démarrer.", "Kabegami could not start."),
        "crashed" => (
            "Kabegami a rencontré une erreur et doit s'arrêter.",
            "Kabegami ran into an error and has to stop.",
        ),
        "see_logs" => ("Les détails sont dans", "The details are in"),
        "fetch_failed" => ("Le téléchargement a échoué :", "The download failed:"),
        "nothing_new" => ("Rien de nouveau cette fois.", "Nothing new this time."),
        "imported" => (
            "fonds importés depuis l'ancien script.",
            "wallpapers imported from the old script.",
        ),
        _ => (key_leak(key), key_leak(key)),
    };
    if french() { fr } else { en }
}

/// "+5 new wallpapers" in the right language and plural.
pub fn new_wallpapers(count: u32) -> String {
    match (french(), count) {
        (true, 1) => "1 nouveau fond d'écran.".into(),
        (true, n) => format!("{n} nouveaux fonds d'écran."),
        (false, 1) => "1 new wallpaper.".into(),
        (false, n) => format!("{n} new wallpapers."),
    }
}

/// An unknown key shows as itself, so a missing text is visible instead of crashing.
fn key_leak(key: &str) -> &'static str {
    Box::leak(key.to_string().into_boxed_str())
}
