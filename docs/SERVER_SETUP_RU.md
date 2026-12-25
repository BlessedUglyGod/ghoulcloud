# Сервер входа: запуск и уход

Сервер нужен, чтобы друзья входили без ключей: SoundCloud выдаёт доступ только программе с секретным ключом, а ключ нельзя класть в EXE. Сервер живёт на Cloudflare Workers Free. Карта не нужна. На бесплатном тарифе при превышении лимита запросы отклоняются до полуночи UTC, счёт не выставляется ([лимиты](https://developers.cloudflare.com/workers/platform/limits/), [хранилище](https://developers.cloudflare.com/durable-objects/platform/pricing/)).

## Один раз
1. Создай бесплатный аккаунт на https://dash.cloudflare.com/sign-up. Платный тариф не включай.
2. Нужна программа SoundCloud с Client ID и Client secret, для неё SoundCloud требует подписку Artist Pro. Поставь Node.js, открой PowerShell в папке `server`, выполни `npm install --no-save wrangler` и запусти `.\Deploy.ps1`. Откроется страница Cloudflare, нажми Allow. Потом скрипт спросит контакт и ключи SoundCloud. Ключи уходят сразу в Cloudflare.
3. Впиши адрес, который назовёт скрипт, в Redirect URI на https://soundcloud.com/you/apps. Без этого SoundCloud откажет во входе.
4. Собери архив заново: `python scripts/package.py EXE ПАПКА`. Рядом с программой ляжет `service.json` с адресом сервера.
5. `.\Invite.ps1` даст код. Отправь другу архив и код.

## Потом
- Приглашения удобнее в приложении: Аккаунт, «Приглашения». Страницу видит только тот, кого сервер знает как владельца (`POST /v1/admin/owner` с ключом владельца и ID его приглашения).
- `.\Invite.ps1 -List`: коды, сроки и сколько людей вошло. Имён сервер не знает.
- `.\Invite.ps1 -Remove ID`: забрать код и доступ у всех, кто по нему вошёл.
- `.\Deploy.ps1 -CodeOnly`: новый код сервера, никто не вылетит.
- Ключ SoundCloud утёк: смени его в SoundCloud и выполни `node wrangler.js secret put SC_CLIENT_SECRET`.

## Пределы
- 25 человек, меняется в `core.mjs` (`maxUsers`).
- SoundCloud считает запросы на всё приложение: около 100 в минуту и 500 запросов лайков в сутки. Запуск у одного человека это 3 запроса, из них один за лайками.
- Адрес `workers.dev` привязан к твоему аккаунту. Если он сменится, нужен новый архив, и всем придётся войти заново.
