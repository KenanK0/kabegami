// The palette's words, in French (the source) and English. The app picks the language (the page's
// address carries it), so the palette speaks like the tray; without it, the browser's language.
// Step 5 brings the full interface's translations; these keys will move there.

export type Lang = "fr" | "en";

const asked = new URLSearchParams(location.search).get("lang") ?? navigator.language;
export const lang: Lang = asked.toLowerCase().startsWith("fr") ? "fr" : "en";

const fr = {
  previous: "Précédent",
  next: "Suivant",
  favourite: "Favori",
  unfavourite: "Retirer des favoris",
  ban: "Bannir",
  info: "Fiche",
  close: "Fermer",
  enterKey: "Entrée",
  escKey: "Échap",
  isFavourite: "Dans vos favoris",
  whyBan: "Pourquoi le bannir ?",
  reasons: ["Pas mon style", "Fanservice", "Mauvaise qualité", "Hors sujet"],
  reasonKeys: ["not my taste", "fanservice", "poor quality", "off topic"],
  back: "Retour",
  banned: (s: number) => `Fond banni. Encore ${s} s pour annuler.`,
  undo: "Annuler",
  suggestion: (n: number, tag: string) => `${n} fonds bannis avaient le tag « ${tag} ».`,
  blockTag: "Bloquer ce tag",
  dismiss: "Ignorer",
  blocked: (tag: string) => `« ${tag} » est bloqué : les prochains téléchargements le refuseront.`,
  wallhaven: (id: string) => `Fond d'écran Wallhaven ${id}`,
  image: (format: string) => `Image ${format}`,
  added: (date: string) => `Ajouté le ${date}`,
  tags: "Tags",
  tagsLoading: "Recherche des tags…",
  tagsOffline: "Tags indisponibles hors connexion.",
  openWallhaven: "Ouvrir sur Wallhaven",
  openFile: "Ouvrir l'image",
  uploadedBy: (name: string) => `Publié par ${name}`,
  source: (where: string) => `Source : ${where}`,
  empty: "Aucun fond pour l'instant.",
  emptyHint: "Kabegami en télécharge au prochain passage, ou tout de suite :",
  downloadNow: "Télécharger maintenant",
  noPicture: "Pas encore de fond sur cet écran.",
  screen: (n: number, of: number) => `Écran ${n} sur ${of}`,
  switchScreen: "Changer d'écran",
  paused: "Rotation en pause",
};

const en: typeof fr = {
  previous: "Previous",
  next: "Next",
  favourite: "Favourite",
  unfavourite: "Remove from favourites",
  ban: "Ban",
  info: "Details",
  close: "Close",
  enterKey: "Enter",
  escKey: "Esc",
  isFavourite: "In your favourites",
  whyBan: "Why ban it?",
  reasons: ["Not my taste", "Fanservice", "Poor quality", "Off topic"],
  reasonKeys: fr.reasonKeys,
  back: "Back",
  banned: (s: number) => `Wallpaper banned. ${s} s left to undo.`,
  undo: "Undo",
  suggestion: (n: number, tag: string) => `${n} banned wallpapers had the tag “${tag}”.`,
  blockTag: "Block this tag",
  dismiss: "Dismiss",
  blocked: (tag: string) => `“${tag}” is blocked: future downloads will refuse it.`,
  wallhaven: (id: string) => `Wallhaven wallpaper ${id}`,
  image: (format: string) => `${format} image`,
  added: (date: string) => `Added on ${date}`,
  tags: "Tags",
  tagsLoading: "Looking up the tags…",
  tagsOffline: "Tags unavailable offline.",
  openWallhaven: "Open on Wallhaven",
  openFile: "Open the picture",
  uploadedBy: (name: string) => `Uploaded by ${name}`,
  source: (where: string) => `Source: ${where}`,
  empty: "No wallpaper yet.",
  emptyHint: "Kabegami downloads some on its next run, or right now:",
  downloadNow: "Download now",
  noPicture: "No wallpaper on this screen yet.",
  screen: (n: number, of: number) => `Screen ${n} of ${of}`,
  switchScreen: "Switch screen",
  paused: "Rotation paused",
};

export const t = lang === "fr" ? fr : en;

const numbers = new Intl.NumberFormat(lang);
const dates = new Intl.DateTimeFormat(lang, { dateStyle: "long" });

/** 3 840 × 2 160 px */
export function size(width: number | null, height: number | null): string {
  if (width == null || height == null) return "";
  return `${numbers.format(width)} × ${numbers.format(height)} px`;
}

export function date(iso: string): string {
  const d = new Date(iso);
  return Number.isNaN(d.getTime()) ? iso : dates.format(d);
}

/** "www.pixiv.net" for an address; null for anything else. */
export function website(source: string): string | null {
  if (!/^https?:\/\//.test(source)) return null;
  try {
    return new URL(source).hostname.replace(/^www\./, "");
  } catch {
    return null;
  }
}
