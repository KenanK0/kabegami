//! The few texts the Rust side shows (tray menu, notifications), in French or English after the
//! system language. The interface gets its own, fuller translations in step 5.

use std::sync::LazyLock;

static FRENCH: LazyLock<bool> =
    LazyLock::new(|| sys_locale::get_locale().is_some_and(|l| l.to_lowercase().starts_with("fr")));

/// The language of the app's texts, for its pages too, which would otherwise follow WebView2's.
pub fn lang() -> &'static str {
    if *FRENCH { "fr" } else { "en" }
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
            "Le raccourci de la palette est déjà pris par une autre app : changez-le dans settings.json.",
            "Another app already uses the palette's shortcut: change it in settings.json.",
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
        "fetch_failed" => ("Le téléchargement a échoué :", "The download failed:"),
        "nothing_new" => ("Rien de nouveau cette fois.", "Nothing new this time."),
        "imported" => (
            "fonds importés depuis l'ancien script.",
            "wallpapers imported from the old script.",
        ),
        _ => (key_leak(key), key_leak(key)),
    };
    if *FRENCH { fr } else { en }
}

/// "+5 new wallpapers" in the right language and plural.
pub fn new_wallpapers(count: u32) -> String {
    match (*FRENCH, count) {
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
