<p align="center">
  <img src="crates/desktop/assets/logo.svg" width="112" alt="Uroboros">
</p>

<h1 align="center">Uroboros</h1>

<p align="center">
  A personal catalogue of games, anime, manga, comics, films and series for Windows.
</p>

<p align="center">
  <a href="https://github.com/coelhomarcus/uroboros/releases/latest">Download</a> ·
  <a href="CLAUDE.md">Architecture</a>
</p>

---

A native app written in Rust with [GPUI](https://www.gpui.rs). Your catalogue is a file on your
computer: no account to make and no server.

## Features

- **Library**: what you are on, want, paused, dropped and finished, with dates, ratings and notes.
- **Accounts**: games, playtime, achievements and friends from Steam, PlayStation and VNDB.
- **Wishlist**: the wishes of every account on one page, with prices and a notice of sales and launches.
- **Progress**: episodes, chapters and issues counted one by one, and when the next episode airs.
- **Profile**: what you are on now, who is online and the statistics of each year.
- **Galleries**, collections, tier lists and 3D boxes.
- **Backup**: a copy every day, and on your Google Drive if you connect it.

It is not a launcher: it does not start or install games. The interface is in Portuguese.

## Install

Download `Uroboros.App-win-Setup.exe` from the
[latest release](https://github.com/coelhomarcus/uroboros/releases/latest) and open it. The installer
is not signed, so Windows may ask you to confirm. The app updates itself.

## Integrations

All optional, set up in **Configurações > Integrações**, which says how to get each key.

| For                | Services                                                                        |
| ------------------ | ------------------------------------------------------------------------------- |
| Accounts           | Steam, PlayStation, VNDB                                                        |
| Games              | IGDB, Steam, VNDB, SteamGridDB, RAWG, HowLongToBeat, LaunchBox, GameTDB          |
| Anime and manga    | AniList, MyAnimeList, Kitsu                                                     |
| Comics             | Comic Vine                                                                      |
| Films and series   | TMDB                                                                            |
| Translation        | DeepL                                                                           |

This product uses the TMDB API but is not endorsed or certified by TMDB.

## Your data

Everything is in `%LOCALAPPDATA%\Uroboros`, and uninstalling keeps it. The keys are in the Windows
Credential Manager and never go in a backup.

## Build

Needs Rust and the Visual Studio Build Tools (C++ tools and Windows SDK).

```powershell
cargo run -p uroboros-desktop
cargo test --workspace
cargo build --release -p uroboros-desktop
```

How the project is laid out, and how a version is released, is in [CLAUDE.md](CLAUDE.md).
