# Developer Tools

Official local utility plugin for Flickdash, built only with `@flickdash/api`.

- JSON format / minify
- Base64 encode / decode
- URL encode / decode
- Unix timestamp converter
- UUID v4 generator

All transformations run inside the plugin process. Inputs are never written to
storage, logs or the network; the manifest declares only `clipboard.write` and
no network hosts.

```bash
node cli/bin/flickdash-plugin.mjs build official-plugins/developer-tools
node cli/bin/flickdash-plugin.mjs validate official-plugins/developer-tools
node cli/bin/flickdash-plugin.mjs test official-plugins/developer-tools
node cli/bin/flickdash-plugin.mjs package official-plugins/developer-tools
node cli/bin/flickdash-plugin.mjs dev official-plugins/developer-tools
```
