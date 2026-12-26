// Runs the sign-in server on any PC or server with Node 20 or newer. No packages to install.
// HTTPS has to be in front of it, except on this same PC.
import { createServer } from 'node:http';
import { existsSync, readFileSync, renameSync, writeFileSync } from 'node:fs';
import { broker } from './core.mjs';

/** One JSON file, replaced as a whole. Enough for a circle of friends. */
export function fileStore(path) {
  const rows = new Map(existsSync(path) ? Object.entries(JSON.parse(readFileSync(path, 'utf8'))) : []);
  const save = () => {
    writeFileSync(`${path}.tmp`, JSON.stringify(Object.fromEntries(rows)), { mode: 0o600 });
    renameSync(`${path}.tmp`, path);
  };
  return {
    get: async (k) => structuredClone(rows.get(k)),
    put: async (k, v) => { rows.set(k, structuredClone(v)); save(); },
    delete: async (k) => { if (rows.delete(k)) save(); },
    list: async ({ prefix }) => new Map([...rows].filter(([k]) => k.startsWith(prefix)).map(([k, v]) => [k, structuredClone(v)])),
  };
}
export function serve(options) {
  const handle = broker(options);
  return createServer(async (req, res) => {
    try {
      const chunks = [];
      let size = 0;
      for await (const c of req) {
        size += c.length;
        if (size > 131_072) return void res.writeHead(413).end();
        chunks.push(c);
      }
      const has = !['GET', 'HEAD'].includes(req.method);
      const out = await handle(new Request(`http://localhost${req.url}`, {
        method: req.method, headers: req.headers, body: has && size ? Buffer.concat(chunks) : undefined,
      }), req.socket.remoteAddress);
      res.writeHead(out.status, Object.fromEntries(out.headers)).end(Buffer.from(await out.arrayBuffer()));
    } catch {
      res.writeHead(400).end();
    }
  });
}

if (process.argv[1]?.endsWith('node.mjs')) {
  const need = (k) => process.env[k] || (console.error(`${k} is not set`), process.exit(2));
  const redirect = new URL(need('SC_REDIRECT'));
  const here = redirect.hostname === '127.0.0.1';
  if (redirect.protocol !== 'https:' && !here) {
    console.error('SC_REDIRECT must be https');
    process.exit(2);
  }
  // A stand-in for SoundCloud on this same PC, for tests.
  const test = process.env.SC_TEST_ORIGIN;
  if (test && new URL(test).hostname !== '127.0.0.1') {
    console.error('SC_TEST_ORIGIN is only for 127.0.0.1');
    process.exit(2);
  }
  const port = Number(process.env.PORT ?? (here && redirect.port) ?? 8787) || 8787;
  serve({
    clientId: need('SC_CLIENT_ID'), clientSecret: need('SC_CLIENT_SECRET'), redirect: need('SC_REDIRECT'),
    key: need('BROKER_KEY'), adminKey: need('ADMIN_KEY'), contact: process.env.CONTACT,
    ...(test && { auth: test, api: test }),
    store: fileStore(process.env.STORE ?? 'sign-in-data.json'),
  }).listen(port, '127.0.0.1', () => console.log(`GhoulCloud sign-in server on 127.0.0.1:${port}`));
}
