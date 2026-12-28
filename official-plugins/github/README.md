# GitHub

Official Flickdash GitHub sample plugin using only `@flickdash/api`.

- OAuth 2.0 PKCE sign-in through `OAuth.PKCEClient`, with tokens kept in the
  system credential store by the host; sign-out removes them.
- Repository search with pagination.
- Repository issues and pull requests with pagination.
- Open items in the browser and copy their URLs.

Network access is restricted to `api.github.com` and `github.com`.

```bash
node cli/bin/flickdash-plugin.mjs build official-plugins/github
node cli/bin/flickdash-plugin.mjs validate official-plugins/github
node cli/bin/flickdash-plugin.mjs test official-plugins/github
node cli/bin/flickdash-plugin.mjs package official-plugins/github
```

Automated tests use simulated OAuth and GitHub responses. A real GitHub OAuth
app, callback flow and live API access remain manually unverified.
