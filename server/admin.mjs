// Invitations. The key is read from ADMIN_KEY, never from the command line.
//   node admin.mjs https://SERVER invite [people] [days]
//   node admin.mjs https://SERVER list
//   node admin.mjs https://SERVER remove ID      the invitation and everyone who used it
const [server, what, a, b] = process.argv.slice(2);
const key = process.env.ADMIN_KEY;
if (!server || !key || !['invite', 'list', 'remove'].includes(what)) {
  console.error('Set ADMIN_KEY, then: node admin.mjs https://SERVER invite [people] [days] | list | remove ID');
  process.exit(2);
}
const call = {
  invite: ['POST', '/v1/admin/invites', { uses: Number(a ?? 1), days: Number(b ?? 14) }],
  list: ['GET', '/v1/admin'],
  remove: ['DELETE', `/v1/admin/invites?id=${encodeURIComponent(a ?? '')}`],
}[what];
const r = await fetch(new URL(call[1], server), {
  method: call[0], headers: { authorization: `Bearer ${key}` }, body: call[2] && JSON.stringify(call[2]), redirect: 'error',
});
console.log(await r.json());
process.exitCode = r.ok ? 0 : 1;
