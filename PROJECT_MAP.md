# NullCloud 0.30.0 · Project map

A native Windows music player in Rust with egui. No WebView. Start with the row you need, not with the whole tree.

| Path | Use it for |
|---|---|
| `src/main.rs`, `src/desktop.rs` | Entry point, `--self-test`, startup, saving, what the deck tells Discord |
| `src/desktop/model.rs` | The App struct, pages, events, cached lists. Included by the client and by the UI check |
| `src/desktop/shell.rs` | One frame: worker answers in, message on top, when to redraw |
| `src/desktop/desk.rs` | Layout (`Plan`), top search, menu and its editor, playlists, side panel, shortcuts |
| `src/desktop/pages.rs`, `settings.rs` | Home, Search, Library, Favorites, playlists, Queue; Account and Settings |
| `src/desktop/track_rows.rs` | The track row: click, heart, queue, menu. Draws only visible rows |
| `src/desktop/controls.rs` | Player strip: buttons, time line, volume |
| `src/desktop/transport.rs` | What a press means: play, open SoundCloud, next, back, shuffle |
| `src/flow.rs` | Rules of what plays next. Pure, tested |
| `src/desktop/player.rs` | The audio thread. Moves on without the window. Self-test |
| `src/desktop/media.rs` | Media keys, headset buttons, the Windows media panel. Presses go to the audio thread, not to the window |
| `src/update.rs`, `src/desktop/updater.rs` | Updates: judging the note (pure, tested); fetching, signature, swapping the file |
| `src/together.rs` | Listening together: what goes over the wire, how the deck keeps in step (pure, tested) |
| `src/desktop/party.rs`, `together_page.rs`, `invite_link.rs` | The session thread; its page; the entry that lets Discord start the app |
| `src/desktop/profile_page.rs` | SoundCloud profiles, in memory only |
| `src/desktop/social.rs` | Feed, recently played, the page of a track with comments, likes, reposts, follows, people and playlists in the search, links |
| `src/desktop/letters.rs` | Rare alphabets and emoji: which font of Windows has them, read when the first letter comes up |
| `src/mark.rs`, `src/desktop/mark.rs` | A cloud, letters or a picture instead of the paw, cut into a shape for the glass. The icon of the window and its shortcut |
| `src/desktop/resume.rs` | The restart after an update: what is handed over and how the window returns |
| `src/desktop/station_page.rs` | Stations and SoundCloud's selections, in memory only |
| `src/rhythm.rs` | The rhythm game without a window: finding beats, laying circles, judging presses (pure, tested) |
| `src/desktop/game.rs`, `fingers.rs`, `hear.rs` | Its tab and its round, the exact moments of the keys, reading files and keeping charts |
| `src/paint.rs` | The listener's own colors: one color to a whole palette, flow, contrast (pure, tested) |
| `src/desktop/invites.rs` | The owner's invitations page |
| `src/desktop/tape.rs` | One decoder for files: all formats, seek, length |
| `scripts/icon.py`, `assets/icon/`, `build.rs` | The picture of the window and the EXE, made from one source; `discord-icon.png` from another |
| `src/hls.rs`, `src/desktop/live.rs` | SoundCloud streams: the list of pieces (pure, tested); loading and decoding ahead, in memory only |
| `src/presence.rs`, `src/desktop/discord.rs` | Discord card: content and pace (pure, tested); the pipe thread |
| `src/desktop/local_library.rs` | File dialog, dropped files and folders, tags, covers |
| `src/desktop/account.rs`, `src/api.rs`, `src/catalog.rs` | SoundCloud requests, tokens, checked addresses |
| `src/service.rs`, `src/desktop/service_win.rs` | Sign-in for everyone through the server: address, browser return, error words (pure, tested); the requests |
| `src/desktop/credentials.rs` | Windows encryption of the sign-in, test profile, opening the browser |
| `src/oauth.rs`, `src/desktop/oauth_win.rs` | The owner's own key on their own PC, only without `service.json` |
| `src/desktop/glass.rs`, `icons.rs`, `motion.rs`, `theme.rs` | What every piece of glass is like, drawn icons, press, paw prints, glass that flows from line to line, colors, Russian for worker messages |
| `src/desktop/lens.rs`, `src/desktop/shaders/` | The glass itself on the graphics card: a copy of what is behind, its blur, the bent edge, paws, the wallpaper. `glass.rs` has a plain way for cards that cannot do it |
| `src/desktop/puppet.rs` | Only with `--features puppet`: a script moves the pointer in the real window and photographs it |
| `src/lib.rs` | Saved state, menu order, playlists |
| `server/core.mjs` | The sign-in server: all rules, no platform code |
| `src/osu.rs`, `src/desktop/atlas.rs`, `maps.rs` | Maps of OSU: reading and matching (pure, tested), their pages, the disk |
| `src/ghost.rs`, `src/desktop/ghosts.rs` | A finished round to play against (pure, tested), its files and challenges |
| `src/transfer.rs`, `src/desktop/transfer_page.rs`, `movers.rs` | Lists from other services: reading and matching (pure, tested), the page, files and the slow search |
| `src/skin.rs`, `src/desktop/dress.rs`, `skins.rs` | Skins of OSU: archive and skin.ini (pure, tested), choosing and drawing, the disk. `assets/skins`: those that come with the app, with their licences |
| `src/club.rs`, `src/desktop/club_page.rs`, `stick.rs` | Shared rhythms, comments, messages and stickers: what they are, their pages, pictures on the disk |
| `server/judge.mjs` | A round played again from its presses, points. The same rules as in `src/rhythm.rs` |
| `server/club.mjs` | The same on the server. Lists are kept ready (`top`, `song:`, `own:`), nothing is searched through |
| `server/together.mjs` | Common queue, clock, list of people |
| `server/worker.mjs`, `wrangler.jsonc`, `Deploy.ps1`, `Invite.ps1` | Cloudflare wrapper, publishing, invitations |
| `server/node.mjs`, `admin.mjs` | The same server on any PC, used by the tests |
| `server/soundcloud.fake.mjs`, `server.test.mjs` | Stand-in for SoundCloud, server tests |
| `tools/ui-check/` | The shipping window without Windows: input checks and pictures |
| `docs/` | `AUTH_ARCHITECTURE.md`, `SERVER_SETUP_RU.md`, `THIRD_PARTY.txt` |

## Rules that are easy to break
- The audio thread owns playback. The window sends commands and the plan ahead, then follows notes. Never decide the next track in the window alone: Windows does not draw a minimized window.
- Every change of the library goes through `App::save`. It also renews the cached lists.
- Requests that need no place of their own in `Event` go through `App::ask` in `account.rs`: a question on a worker, a closure for the answer in the window. Tests call the `*_came` functions instead.
- SoundCloud counts requests of all listeners together: 1,500 starts and 500 like requests (reading them counts) a day, about 100 others a minute. Ask for something when a page needs it, once.
- Account likes live in memory only. They must not reach `library.json`.
- While people listen together the server owns the queue and the clock. Buttons of the deck go through `Taker` in `player.rs`, never straight to the sound.
- Glass shows what was painted before `lens::scene`. A piece that floats above other things has `above: true` and looks again.
- `tools/ui-check` has no graphics card and checks the plain way. Look at the glass itself with `puppet`.
- Redraws are requested, never constant. Check the idle test in `motion_check.rs` after touching motion.
- User data: `%LOCALAPPDATA%\GhoulCloud`. Files `sc-app.dpapi` and `sc-account.dpapi` belong to one Windows user and are never packaged.
- `service.json` (see `service.example.json`) next to the program holds the public server address. No secret may ever be added to it.
- Catalog tracks saved in the app belong to an account (`State.owners`). Read tracks through `find`, `filtered` or `shown`, never straight from `tracks`.
- `GHOULCLOUD_PROFILE` with a full path starts the app on another profile, next to the real one.

- SoundCloud sound: only through `api::stream`, only tracks it calls playable, never to disk, always with uploader, logo and link.

## Checks
```
ghoulcloud.exe --stream-test report.txt    needs a signed-in user, plays nothing aloud
cargo test --lib --locked
node --test server/server.test.mjs
cargo run --release --locked --manifest-path tools/ui-check/Cargo.toml -- --self-check
cargo build --release --features puppet    then GHOULCLOUD_PUPPET=FOLDER and commands in FOLDER/do.txt
ghoulcloud.exe --self-test report.txt [files to decode]
```
