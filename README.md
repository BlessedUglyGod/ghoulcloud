# NullCloud

*Formerly GhoulCloud. The address of this repository, the settings folder and the update file keep the old name, so that older copies go on updating themselves.*

An unofficial Windows music player that uses the SoundCloud API. Written in Rust with egui, no WebView.

**The app comes without a name.** Null means nothing is chosen yet: you write the first word yourself, and pick the icon, the prints, the colors and the menu. It is a shell for you to finish.

![The window, with made-up tracks](docs/window.jpg)

> **Just want to listen?** Download the ready app from the [NullCloud page](https://blesseduglygod.github.io/ghoul-bus-wiki/#ghoulcloud). It is free, but this is a closed test, not a public service: SoundCloud sign-in works by invitation only.
>
> **Building it yourself?** This source does not work out of the box. It needs your own SoundCloud API credentials and your own hosting. No keys or tokens are included.

## Disclaimer
- Not an official SoundCloud app. Not made, endorsed or supported by SoundCloud. SoundCloud is a trademark of its owner.
- Free and non-commercial, provided as is, without any warranty. You are responsible for how you use it and for following the [SoundCloud API terms](https://developers.soundcloud.com/docs/api/terms-of-use). SoundCloud can limit or withdraw API access at any time.
- It does not download or save tracks, does not unlock previews, blocked tracks or Go+ content, and never asks for a SoundCloud password.

## What it does (0.31.0)
- Plays your SoundCloud likes, playlists and search results inside the app, and music files from the PC.
- Music does not end: after the last result or the last track of a list the app goes on with similar ones, also while minimized.
- Queue, shuffle, repeat, local playlists. Broken or missing tracks are skipped with a reason.
- SoundCloud's selections (Daily Drops, Weekly Wave, Your Mix) and stations of similar tracks, with likes.
- The feed of the people you follow, and what you heard last on SoundCloud.
- A page for every track with its comments. Comments come up over the sound wave while the track plays, and you can write your own about a moment.
- Real likes, reposts and follows. Nothing changes on SoundCloud without a press.
- Search for tracks, people and playlists. A SoundCloud link put into the search opens its page.
- SoundCloud profiles: yours and other people's, with tracks, reposts, likes, playlists, followers and followings.
- Listen together: one common queue for up to eight people, invitations from the app, by code or from Discord.
- Rhythms of others for the same tracks, with half-star marks and comments, with or without a name. Stickers from any picture. Private messages. All of it is kept sealed on the sign-in server, whose owner holds the key.
- Music from other services: a list in CSV, TXT or M3U, the data archive of Spotify, or pasted lines. The app looks for every track on SoundCloud and puts them into a playlist or the favorites.
- Points (pp), a level and a list of places in the rhythm game. The server plays every round again from its presses. Others see your name, and your Discord or SoundCloud only if you choose so.
- Maps of OSU that lie on your PC are offered for the track they belong to. The list of shared rhythms can be searched and sorted. A shared map of OSU is only named there, with its author and a link: the map itself stays with its author.
- Ghosts in the rhythm game: play against your own best round, or send it to a friend as a file.
- Skins for the rhythm game: five come with the app, more can be added from OSU. Circles, digits, sounds and the cursor may each come from a skin of its own.
- A rhythm game: the app finds the beat, or you tap the tempo or the whole rhythm. Mouse buttons and any keys, four levels, three sets of hit sounds, words of the song when a file has them. With your own files, and as a beta with tracks of SoundCloud from their three dots. The beta is not approved by SoundCloud, is off until you turn it on, and may be switched off.
- Media keys, also while minimized. Pause twice: next track.
- Liquid glass drawn by the graphics card: it blurs what lies behind and bends it at the edges. Without OpenGL 3.1 the window is painted in a plain way.
- Colors from the cover of the track that plays, part by part if you like. Or black with grey, the default. Three more colors, or your own accent, background, panels, text and paws, gradient and RGB flow. A menu you can rearrange.
- Discord status, off until the listener says yes, under the name you gave the app.
- The paws and the icon of the app can be replaced by a cloud, letters, digits or your own picture.
- Updates itself with one signed file and restarts unnoticed when nothing plays.
- Everyone signs in with their own SoundCloud account and an invitation. The owner manages invitations in the app.
- English and Russian.

Not a full SoundCloud client: no uploads, private messages, editing of playlists on SoundCloud or offline listening. What changed in each version: [CHANGELOG.md](CHANGELOG.md).
## What you need to run your own
1. **SoundCloud API credentials.** SoundCloud gives them only with an [Artist Pro subscription](https://developers.soundcloud.com/docs/api/register-app.html).
2. **Hosting for the sign-in server** in `server/`. It keeps the client secret out of the program. Written for Cloudflare Workers, the free plan is enough for a few people. Steps, in Russian: [docs/SERVER_SETUP_RU.md](docs/SERVER_SETUP_RU.md).
3. **Windows and Rust** to build:

```
cargo build --release --locked
```

Copy `service.example.json` to `service.json` next to the EXE and put your server's address in it. For the Discord status, set `GHOULCLOUD_DISCORD_APP` to your own Discord application ID before building, and change `PAGE` in `src/presence.rs` to your own page. Builds without the author's `GHOULCLOUD_UPDATE_KEY` never update themselves.

Where things are in the code: [PROJECT_MAP.md](PROJECT_MAP.md). How sign-in works: [docs/AUTH_ARCHITECTURE.md](docs/AUTH_ARCHITECTURE.md).

## Contact
Questions, or want to try the app without your own API access and hosting? Write on Telegram: [@bluntcell](https://t.me/bluntcell). Invitations are given only for testing the app. Access is temporary and can be withdrawn at any time.

## Credits
- **BlessedUglyGod**: idea, direction, design decisions, testing.
- **Claude**, the AI assistant by Anthropic: the code, tests and documentation since version 0.5.0.

## License
[MIT](LICENSE): use it as you like, but keep the copyright notice with the author's name. The skins in [assets/skins](assets/skins/README.md) are not under it: each keeps the licence of its author, some only for non-commercial use. The Rubik fonts are under the [OFL](assets/rubik/OFL.txt), libraries are listed in [docs/THIRD_PARTY.txt](docs/THIRD_PARTY.txt).

---

## По-русски
NullCloud это неофициальный музыкальный плеер для Windows на Rust, который работает через API SoundCloud. К компании SoundCloud он отношения не имеет.

**У приложения изначально нет имени.** Null значит, что ничего не выбрано: первое слово пишешь сам, а ещё выбираешь иконку, следы, цвета и меню.

**Просто слушать:** готовая программа лежит на [странице NullCloud](https://blesseduglygod.github.io/ghoul-bus-wiki/#ghoulcloud). Она бесплатная, но это закрытый тест, а не публичный сервис: вход в SoundCloud только по приглашению.

**Собрать своё:** исходный код сам по себе не заработает. Нужны свои ключи SoundCloud API (их дают только с подпиской Artist Pro) и свой хостинг для сервера входа. Ключей и токенов здесь нет.

Что нового в каждой версии: [CHANGELOG.md](CHANGELOG.md) и [Releases](https://github.com/BlessedUglyGod/ghoulcloud/releases).

Есть вопросы или хочешь попробовать без своего API и хостинга? Пиши в Telegram: [@bluntcell](https://t.me/bluntcell). Приглашение даю только для теста приложения, доступ временный, и я могу его отозвать.

Идея, решения и проверка: BlessedUglyGod. Код, тесты и документация начиная с версии 0.5.0: Claude, ИИ-ассистент компании Anthropic.
