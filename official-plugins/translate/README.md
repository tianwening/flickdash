# Translate

Official Flickdash translation plugin using only `@flickdash/api`.

- Translate typed text or the current selection.
- Pick source and target languages; defaults come from plugin preferences.
- The DeepL API key lives only in the system credential store through `Secrets`.
- Network requests are limited to `api-free.deepl.com` and `api.deepl.com`.
- Input text is never written to storage or logs, and error messages never echo it.

```bash
node cli/bin/flickdash-plugin.mjs build official-plugins/translate
node cli/bin/flickdash-plugin.mjs validate official-plugins/translate
node cli/bin/flickdash-plugin.mjs test official-plugins/translate
node cli/bin/flickdash-plugin.mjs package official-plugins/translate
```

Automated tests use a simulated DeepL endpoint. Real DeepL accounts and network
access are not required and remain untested until manually verified.
