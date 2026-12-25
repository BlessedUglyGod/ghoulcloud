# Changelog

## 0.8.0 · Keys, colors, invitations
- Media keys and headset buttons: pause, next, previous, also while the window is minimized. Pause twice within 0.45 s is the next track. The track stands in the Windows media panel.
- Your own color for the whole app, menu included: one color, a gradient, two colors that flow, or RGB, at five speeds. Words on buttons stay readable with any color.
- Discord needs no setup: the application number is built in. The app asks once, while music plays, whether to show the card.
- Invitations page for the owner: create, copy, see what is active, change places, days and the note, delete the code alone or with its people.

## 0.7.0 · SoundCloud plays here
- A click on a SoundCloud track plays it in GhoulCloud, with pause, seek, queue and the next track. The site opens only from the track's SoundCloud mark or its menu.
- Tracks come from SoundCloud's documented streams, are decoded ahead in memory and never saved.
- When a track cannot play, the app says why and goes on to the next one. When the network is gone, it stops at the same place.
- Uploader, SoundCloud's logo and a link to the original stand in the player, as SoundCloud asks of custom players.
- The Discord card now works for SoundCloud tracks, with their covers.
- Sharper covers, and fancy letters in names are readable.

## 0.6.0 · Everyone signs in
- Sign in with your own SoundCloud account. No key, no developer account, one invitation code the first time.
- A sign-in server for Cloudflare Workers Free holds the SoundCloud key. Publishing and invitations are two scripts.
- The sign-in survives a restart. Sign-out and switching ask first and revoke the access.
- Lost connection, busy SoundCloud, revoked access, wrong code: each says what happened and what to do.
- Two accounts on one PC do not see each other's saved tracks.
- Search works with your own sign-in.
- Previews and blocked tracks are left out.
- The first start speaks Russian when Windows does. Voice input can fill in fields.
- Corrected text: SoundCloud has no read-only permission. The app only reads, but the permission itself is wider.

## 0.5.0 · Listening first
- A click on a cover or title plays a local file, or opens a catalog track on SoundCloud. The rest of the list plays after it.
- New audio thread: tracks change in a minimized window, broken and missing files are skipped, the sound device is released 20 seconds after a pause.
- New decoder: FLAC can be rewound, the length of every tested format is known.
- Favorites shows SoundCloud likes and local tracks together, without doubles. The next page loads at the end of the list.
- New layout: search always on top, playlists always on the left, cover and next tracks beside the list in a wide window. The window uses the whole screen.
- Edit menu: drag the entries, saved across restarts, one press back to the default.
- Discord card "Listening to GhoulCloud", off by default.
- The SoundCloud key and sign-in are kept encrypted by Windows. Before, a typed key and every sign-in were lost on exit.
- Whole folders can be dropped. The file dialog no longer freezes the window.
- Messages stand above the player and go away. Before, one message left the time line half as long.
- Works with screen readers. A second start shows the open window.
- Reference sign-in server for friends in `server/`, not deployed.

## 0.4.2 · Sign-in repair
- Use the exact loopback HTTP redirect `http://127.0.0.1:42967/callback` with bounded GET parsing, host validation, matching OAuth state and PKCE exchange. A static browser page acknowledges receipt, without exposing account data or tokens.
- Discover the canonical Windows LocalAppData folder instead of relying on shortcut environment variables; keep previous protected app credentials and library.
- No modification of music playback, catalog scope or personal permissions. Provider redirect and real sign-in still require confirmation on Windows.

## 0.4.1 · Glass Desk

- Ported the desk’s press, Back.Out release, focus/hover halo, one opening shine and temporary paw prints into the native painter. Controls keep fixed input geometry.
- Added a saved Reduce motion switch. Header inks, clipped cards, menus, sliders and fields protect their input. Resizing preserves a print’s relative position and age.
- Added timed render evidence and tests for real Tab, key repeats, pointer cancellation, visibility, language, both tints and both viewport sizes. Theme-drop identity now survives a language change.

## 0.4.0 • Glass Desk
- Replaced the three edge-to-edge dashboard columns with a centered material board, floating cards, functional numbered rail, pink/blue glass drops, original cassette illustration and native player strip. Used three bundled OFL type weights with Cyrillic.
- Queue available at every supported width, correct typing focus, real search, grouped local playlists, fitted track labels and direct accessible controls. Russian and English navigation, preferences and common status messages.
- Headless verifier exercises the same production UI at two viewport sizes, real keyboard/pointer interactions and fixture-only layouts.

## 0.3.1
- Cancel account authorization locally instead of waiting for timeout. If browser permission was already granted, review access in official SoundCloud settings.
- Bound all metadata JSON reads; preserve refresh token on transient failure and stop pagination on self-repeating cursors.
- Windows x64 release compiled; 28 portable tests passed. Actual device and personal account login pending.

## 0.3.0
- Modular UI/controller structure, separate portable catalog and OAuth model, typed payloads, safe URL validation, pagination, real authorized artwork with decode/memory bounds.
- Empty home state now uses clear real import/discover actions, no fake tracks. Local queue excludes remote links; manual Next skips repeat, previous/recovery state improved, confirmation for playlist deletion. Single-instance native main window guard.
- 28 portable tests, including RFC PKCE vector, malformed/duplicate callback fields, wrong origin, artwork allowlist, older state sanitization, repeat/queue related invariants and persistence. Runtime 0.3.0 still needs Windows/device verification and real OAuth consent.
- Background local metadata/cover workers (maximum 3 cover jobs and one import), efficient batch insertion, search/sort, playlist rename, queue reorder, clearer RU labels, compact track rows, throttled volume saves and seek-on-release.
- Project map, exact handoff, acceptance/API contract, focused next milestones and Windows scripts.

## 0.2.0
- Authorization Code + PKCE source with separate read-only user account session, login callback and disconnect. Compiled but device offline before install/live consent.

## 0.1.1
- Embedded local file tag/cover data, native icon, in-memory token refresh, encrypted current-user app credentials. Real public API and Windows screenshot/quiet audio smoke test confirmed.

## 0.1.0
- Native shell, pink/blue/amber palettes, selection of local files, playback and basic queue/likes/playlists, persistent state and official metadata adapter. Windows launch confirmed.
