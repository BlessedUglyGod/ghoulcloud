// The same server on Cloudflare. One Durable Object holds everything, so two requests can never
// use up the same ticket or refresh token in two places at once.
import { broker } from './core.mjs';

export class SignIn {
  constructor(state, env) {
    this.handle = broker({
      clientId: env.SC_CLIENT_ID, clientSecret: env.SC_CLIENT_SECRET, redirect: env.SC_REDIRECT,
      key: env.BROKER_KEY, adminKey: env.ADMIN_KEY, contact: env.CONTACT, store: state.storage,
    });
  }
  fetch(req) {
    return this.handle(req, req.headers.get('cf-connecting-ip') ?? '');
  }
}
export default {
  fetch(req, env) {
    if (new URL(req.url).protocol !== 'https:') return new Response(null, { status: 403 });
    return env.SIGN_IN.get(env.SIGN_IN.idFromName('one')).fetch(req);
  },
};
