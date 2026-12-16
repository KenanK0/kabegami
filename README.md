# Kabegami

A wallpaper manager for Windows, and for macOS as an experiment. Choose the anime, video games and places you like: Kabegami finds
their wallpapers on [Wallhaven](https://wallhaven.cc), puts a different one on each screen, and
changes them as often as you want. Never NSFW, never fanservice.

Free, open source, no account, no ads, no telemetry. In English and French.

**Kabegami is in beta.**

## What it does

- **Your works, not a category**: pick starter packs, or type a name. Before adding a work, see what
  it would bring, and what would be refused and why.
- **A strict filter**: on top of Wallhaven's own rating, every tag is checked against a blocklist
  that you can change.
- **Your own pictures too**: add your folders. Kabegami never changes or deletes a file there.
- **`Win+Ctrl+W`** (`⌃⌘W` on a Mac) opens a palette over the desktop: next, previous, favourite, ban (with an undo),
  and who made the wallpaper.
- **Your favourites are kept forever.** Other downloads are replaced by newer ones, so the folder
  does not grow without end.
- **Discreet**: it lives in the tray (the menu bar on a Mac), and downloads nothing in battery saver or on a metered
  connection.

## Install on Windows

Download `Kabegami_x.y.z_x64-setup.exe` from the
[latest release](https://github.com/KenanK0/kabegami/releases/latest), and run it. It needs no
administrator rights.

The installer is not signed yet, so Windows shows "Windows protected your PC": choose **More info**,
then **Run anyway**.

Kabegami is made for Windows 10 and 11 (64-bit). So far it has only been tried on Windows 11 23H2:
tell us how it goes on yours.

To uninstall it, use Windows' Settings > Apps. Your wallpapers stay in `Pictures\Kabegami`. Your
settings stay too, unless you tick "Delete the application data".

## Install on a Mac (experimental)

Nobody has tried the Mac version on their own Mac yet: it has only been tested by a script, on
GitHub's Macs. Tell us [how it goes](https://github.com/KenanK0/kabegami/issues) on yours.

It needs macOS 12 or later, on Apple silicon or Intel.

1. Download `Kabegami_x.y.z_universal.dmg` from the
   [latest release](https://github.com/KenanK0/kabegami/releases/latest), open it, and drag Kabegami
   to Applications.
2. Open Kabegami. macOS refuses, because the app is not registered with Apple (that costs $99 a
   year).
3. In System Settings > Privacy & Security, scroll down and choose **Open Anyway**.

If macOS says that Kabegami is damaged, and you downloaded it from this page, run this in Terminal,
then open it again:

```sh
xattr -dr com.apple.quarantine /Applications/Kabegami.app
```

What to know:
- macOS only lets an app change the wallpaper of the virtual desktop (Space) on show. Kabegami gives
  the others the current wallpaper when you go to them.
- Wallpapers change at once, without the "developing" transition of Windows.
- Not tested at all: the first launch of a downloaded copy, several screens, several Spaces, the
  change on unlock, sleep, and updates.

To uninstall it, turn off "Open at login" in its settings, quit it from the menu bar, and put it in
the Trash. Your wallpapers stay in `Pictures/Kabegami`, and your settings in
`~/Library/Application Support/Kabegami`.

## Privacy

Kabegami collects nothing and has no server. It only connects to:
- **wallhaven.cc**, to search for wallpapers and download them. Like any website, it sees your IP
  address and what you search for;
- **github.com**, to look for a new version once a day. You can turn this off in the settings.

On Windows, its windows are drawn by WebView2, a part of Windows, which follows
[Microsoft's privacy statement](https://privacy.microsoft.com/privacystatement); on a Mac, by
WebKit, a part of macOS. Settings, library and logs stay on your computer, in `%APPDATA%\Kabegami`
(`~/Library/Application Support/Kabegami` on a Mac).

## The wallpapers

They belong to their authors. Kabegami shows who published each one, and links to its page and its
source. It is not affiliated with Wallhaven.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md).

## License

GPL-3.0-or-later. See [LICENSE](LICENSE). The licences of the software it is made with are in
`THIRD-PARTY.txt`, next to the installed app (inside it on a Mac, in `Contents/Resources`).
