// What differs between Windows and macOS in the pages.

export const mac = navigator.userAgent.includes("Mac");

/** The key of the usual shortcuts (undo...). */
export const commandKey = (e: KeyboardEvent) => (mac ? e.metaKey : e.ctrlKey);

export const undoKeys = mac ? ["⌘", "Z"] : ["Ctrl", "Z"];

const MAC_KEYS: Record<string, string> = {
  ctrl: "⌃",
  control: "⌃",
  alt: "⌥",
  option: "⌥",
  shift: "⇧",
  super: "⌘",
  cmd: "⌘",
  command: "⌘",
  cmdorctrl: "⌘",
  commandorcontrol: "⌘",
};

/** "Super+Ctrl+W" as keycaps, named and ordered the system's way. */
export function keycaps(shortcut: string, onMac = mac): string[] {
  const keys = shortcut.split("+").map((k) => k.trim());
  if (!onMac) return keys.map((k) => (k === "Super" ? "Win" : k));
  const shown = keys.map((k) => MAC_KEYS[k.toLowerCase()] ?? k);
  const order = (k: string) => ["⌃", "⌥", "⇧", "⌘"].indexOf(k) + 1 || 5;
  return shown.sort((a, b) => order(a) - order(b));
}
