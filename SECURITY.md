# Security Policy

This policy covers the Rust crates (`mdwire-core`, `mdwire-cli`), the npm package
(`@minjun0219/mdwire`, including its `events` and `react` entry points), the Go port, and the
release binaries.

## Supported versions

mdwire is pre-1.0. Only the latest release gets security fixes. Fixes are not backported to
older versions.

## Reporting a vulnerability

Please do not open a public issue. Report privately through GitHub:
[Report a vulnerability](https://github.com/minjun0219/mdwire/security/advisories/new).

Include the channel, the options you used, an input that reproduces the problem, and what you
saw (the output, or the time or memory it took).

mdwire has a single maintainer, so reports are handled on a best-effort basis, without a fixed
response time. Once a fix is released, the advisory is published on GitHub.

## Scope

mdwire turns untrusted text (model output that may carry prompt-injected content) into channel
markup. These count as vulnerabilities:

- `html` channel output that, inserted with `innerHTML` under the default options, runs script,
  adds an attribute, or produces a link or image whose scheme is not on the allowlist.
- The `events` or `react` layer letting such a URL or attribute through.
- Output that breaks out of a channel's syntax where mdwire escapes it — for example an
  unescaped `<` in `slack-mrkdwn` that opens a mention or a link.
- A panic, or time, memory, or output size that grows far out of proportion to the input.
- Release binaries or registry packages that do not match the source in this repository.

These do not:

- Syntax a channel passes through on purpose: `@name` and `#123` on GitHub, platform syntax
  left as written in Markdown channels (such as `<!channel>` in `slack-markdown`), and link URLs
  in channels other than `html`, where the destination app decides what it opens.
- The effect of options the caller widens: extra schemes (`--html-schemes`, `html.schemes`) or
  loading images (`--html-images load`, `html.images`).
- Output that renders differently from what the author meant without crossing the lines above.
  Please open a regular issue for those.
