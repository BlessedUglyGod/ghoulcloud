# Sign-in

Everyone signs in with their own SoundCloud account. The program holds no key and no secret.

## Why a server
SoundCloud treats every client as confidential: a token needs the client secret even with PKCE ([guide](https://developers.soundcloud.com/docs/api/guide.html), checked 2026-12-24). A secret inside an EXE is public, and the [terms](https://developers.soundcloud.com/docs/api/terms-of-use) forbid passing it on. So one small server holds it.

## The way in
1. The app keeps a random verifier and sends its SHA-256, a free loopback port and the invitation code.
2. The server answers with SoundCloud's own page, with its own state and PKCE challenge. The app refuses any other address.
3. The person allows access. The server exchanges the code, asks `/me` who it is and checks the invitation. A known person needs none.
4. The browser is sent to `127.0.0.1` on the same PC with a one-time ticket. Ticket and verifier together open a session.
5. The app asks for an access token (about an hour) and reads SoundCloud directly. Refresh happens on the server, one at a time, because a refresh token works once.
6. Sign-out calls SoundCloud's `/disconnect` and deletes the session.

| Threat | Answer |
|---|---|
| Someone unpacks the EXE | It holds a public address, nothing else |
| A sign-in link is sent to a victim | The ticket goes to the victim's own PC, the sender gets nothing |
| Stolen server data | Tokens are AES-256-GCM, bound to their row, the key is a separate Cloudflare secret. Sessions and codes are hashes, invitations are a hash and a sealed copy for the owner's list, people are keyed labels |
| Two requests with one ticket | One Durable Object handles everything, a ticket works once |
| Stolen PC profile | The session is encrypted by Windows for that user. Sign-out or SoundCloud settings end it |
| A stranger finds the server | No invitation, no session. The permission is given back at once |
| A friend tries the owner's calls | The server checks the role on every call. The role is set only with the owner's key |
| Someone takes over the owner's PC profile | They can manage invitations until the owner signs out. They get no tokens of other people |
| A stranger guesses a session code | 8 letters, sign-in required, limited tries. Codes die with the session |
| Floods | Limits per address and session, in memory only |
| Two people on one PC | Catalog tracks a person saved are shown only to that account and removed at sign-out |

## What is kept
Server: sealed tokens, a keyed account label, dates, invitation counters and which invitation a person used. No names, likes or addresses. Unused sessions are revoked after 180 days, at the next sign-in of anyone. A label stays after sign-out so that no new invitation is needed. Removing the invitation removes it.

Listening together: while a session is open its queue and the profile names of its members, sealed, for 12 hours at most. The list of people who agreed to be seen lives in memory.

PC: the session encrypted by Windows, and title and link of catalog tracks the person saved. Likes and playlists live in memory.

SoundCloud has no read-only permission, so an access token could in theory write. The app writes only what the listener presses: likes, reposts, follows and comments. All of it goes through `Session::change` in `src/api.rs`.

## Open points
- SoundCloud publishes no approval step for this. Its guide describes custom players, its terms exclude an "on-demand listening service" and an app that replicates its overall experience. Where a small private player stands is SoundCloud's decision, and it can withdraw the key.
- Saved title and link between sessions may count as caching.
- The setting "exclude Go+" uses SoundCloud's own `access` field: previews and blocked tracks are left out. For a person with Go+, SoundCloud calls such tracks playable, and the API gives no reliable mark to tell them apart.
