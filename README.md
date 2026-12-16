# Kabegami

A wallpaper manager for Windows. Choose the anime, video games and places you like: Kabegami finds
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
- **`Win+Ctrl+W`** opens a palette over the desktop: next, previous, favourite, ban (with an undo),
  and who made the wallpaper.
- **Your favourites are kept forever.** Other downloads are replaced by newer ones, so the folder
  does not grow without end.
- **Discreet**: it lives in the tray, and downloads nothing in battery saver or on a metered
  connection.

## Install

Download `Kabegami_x.y.z_x64-setup.exe` from the
[latest release](https://github.com/KenanK0/kabegami/releases/latest), and run it. It needs no
administrator rights.

The installer is not signed yet, so Windows shows "Windows protected your PC": choose **More info**,
then **Run anyway**.

Kabegami is made for Windows 10 and 11 (64-bit). So far it has only been tried on Windows 11 23H2:
tell us how it goes on yours.

To uninstall it, use Windows' Settings > Apps. Your wallpapers stay in `Pictures\Kabegami`. Your
settings stay too, unless you tick "Delete the application data".

## Privacy

Kabegami collects nothing and has no server. It only connects to:
- **wallhaven.cc**, to search for wallpapers and download them. Like any website, it sees your IP
  address and what you search for;
- **github.com**, to look for a new version once a day. You can turn this off in the settings.

Its windows are drawn by WebView2, a part of Windows, which follows
[Microsoft's privacy statement](https://privacy.microsoft.com/privacystatement). Settings, library
and logs stay on your computer, in `%APPDATA%\Kabegami`.

## The wallpapers

They belong to their authors. Kabegami shows who published each one, and links to its page and its
source. It is not affiliated with Wallhaven.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md).

## License

GPL-3.0-or-later. See [LICENSE](LICENSE). The licences of the software it is made with are in
`THIRD-PARTY.txt`, next to the installed app.
