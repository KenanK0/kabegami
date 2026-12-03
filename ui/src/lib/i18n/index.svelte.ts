// The window's language: the app's choice (the page's address carries it, and the settings can
// change it live), or else the browser's.

import type { Lang } from "../types";
import { en } from "./en";
import { fr, type Messages } from "./fr";

const asked = new URLSearchParams(location.search).get("lang") ?? navigator.language;
const initial: Lang = asked.toLowerCase().startsWith("fr") ? "fr" : "en";
let current = $state<Lang>(initial);

export const i18n = {
  get lang(): Lang {
    return current;
  },
  set lang(lang: Lang) {
    current = lang;
    document.documentElement.lang = lang;
    // The address carries the language: a reload keeps it.
    const url = new URL(location.href);
    url.searchParams.set("lang", lang);
    history.replaceState(history.state, "", url);
  },
  get t(): Messages {
    return current === "fr" ? fr : en;
  },
};

document.documentElement.lang = initial;
