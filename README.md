# GhoulCloud

An unofficial Windows music player that uses the SoundCloud API. Written in Rust with egui, no WebView.

> **Source code only.** There is no ready program here, and it does not work out of the box. It needs your own SoundCloud API credentials and your own hosting. No keys, tokens or server address are included.

## Disclaimer
- Not an official SoundCloud app. Not made, endorsed or supported by SoundCloud. SoundCloud is a trademark of its owner.
- Free and non-commercial, provided as is, without any warranty. You are responsible for how you use it and for following the [SoundCloud API terms](https://developers.soundcloud.com/docs/api/terms-of-use). SoundCloud can limit or withdraw API access at any time.
- It does not download or save tracks, does not unlock previews, blocked tracks or Go+ content, and never asks for a SoundCloud password.

## What it does (0.8.0)
- Plays your SoundCloud likes, playlists and search results inside the app, and music files from the PC.
- Queue, shuffle, repeat, local playlists. Broken or missing tracks are skipped with a reason.
- Media keys, also while minimized. Pause twice: next track.
- Three glass themes, or your own color, gradient and RGB flow. A menu you can rearrange.
- Discord status, off until the listener says yes.
- Everyone signs in with their own SoundCloud account and an invitation. The owner manages invitations in the app.
- English and Russian.

Not a full SoundCloud client: no uploads, comments or offline listening. What changed in each version: [CHANGELOG.md](CHANGELOG.md).
## What you need
1. **SoundCloud API credentials.** SoundCloud gives them only with an [Artist Pro subscription](https://developers.soundcloud.com/docs/api/register-app.html).
2. **Hosting for the sign-in server** in `server/`. It keeps the client secret out of the program. Written for Cloudflare Workers, the free plan is enough for a few people. Steps, in Russian: [docs/SERVER_SETUP_RU.md](docs/SERVER_SETUP_RU.md).
3. **Windows and Rust** to build:

```
cargo build --release --locked
```

Copy `service.example.json` to `service.json` next to the EXE and put your server's address in it. For the Discord status, set `GHOULCLOUD_DISCORD_APP` to your own Discord application ID before building.

Where things are in the code: [PROJECT_MAP.md](PROJECT_MAP.md). How sign-in works: [docs/AUTH_ARCHITECTURE.md](docs/AUTH_ARCHITECTURE.md).

## Contact
Questions, or want to try the app without your own API access and hosting? Write on Telegram: [@bluntcell](https://t.me/bluntcell). Temporary test access by invitation is possible and can be withdrawn at any time.

## Credits
- **BlessedUglyGod**: idea, direction, design decisions, testing.
- **Claude**, the AI assistant by Anthropic: the code, tests and documentation since version 0.5.0.

## License
[MIT](LICENSE): use it as you like, but keep the copyright notice with the author's name. The Rubik fonts are under the [OFL](assets/rubik/OFL.txt), libraries are listed in [docs/THIRD_PARTY.txt](docs/THIRD_PARTY.txt).

---

## По-русски
GhoulCloud это неофициальный музыкальный плеер для Windows на Rust, который работает через API SoundCloud. К компании SoundCloud он отношения не имеет.

**Здесь только исходный код.** Сам по себе он не заработает: нужны свои ключи SoundCloud API (их дают только с подпиской Artist Pro) и свой хостинг для сервера входа. Ключей, токенов и адреса сервера здесь нет.

Что нового в каждой версии: [CHANGELOG.md](CHANGELOG.md) и [Releases](https://github.com/BlessedUglyGod/ghoulcloud/releases).

Есть вопросы или хочешь попробовать без своего API и хостинга? Пиши в Telegram: [@bluntcell](https://t.me/bluntcell). Могу дать временный доступ по приглашению.

Идея, решения и проверка: BlessedUglyGod. Код, тесты и документация начиная с версии 0.5.0: Claude, ИИ-ассистент компании Anthropic.
