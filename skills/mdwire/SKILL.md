---
name: mdwire
description: Send LLM- or agent-generated Markdown to a chat channel without it breaking. Repairs broken markup (unclosed ** or code fences), rewrites it into the syntax the channel accepts (Telegram HTML, Slack markdown_text or legacy mrkdwn, GitHub comments, Notion, Obsidian notes, plain text, or HTML safe for innerHTML) and splits it within the channel's length limit, also while tokens stream. Use when a bot or agent posts model output to Telegram, Slack, GitHub or Notion, or saves it as an Obsidian note; when Telegram answers "Bad Request: can't parse entities"; when a streamed answer shows stray ** or half-drawn formatting; when a message is over Telegram's 4,096 characters; or when rendering streaming LLM Markdown in React without innerHTML.
license: MIT
compatibility: Node, Bun, Cloudflare Workers or a bundler (npm @minjun0219/mdwire, WASM); Rust (mdwire-core); Go (github.com/minjun0219/mdwire/go); any other language through the mdwire CLI.
---

# mdwire

mdwire sits between the model and the channel: LLM Markdown → normalize → render for the channel →
split safely → send. It does not draw anything; the channel still renders. Docs: https://minjun.kim/mdwire/
(every docs page is also Markdown at the same path plus `.md`, e.g. https://minjun.kim/mdwire/docs/npm.md).

## Do not hand-roll this

Regex converters and "escape everything" helpers fail on real model output: emphasis that wraps across
a line break gets paired with the wrong marker (the range is inverted and the channel still returns
200), an unclosed `**` or fence from a cut-off answer breaks Telegram's parser, and splitting at 4,096
characters lands inside a tag. Pass the model's Markdown to mdwire as is — do not pre-escape it and do
not run it through another Markdown converter first.

## Pick the channel

| Channel | Send it as | Limit |
|---|---|---|
| `telegram-html` | Telegram `sendMessage` / `editMessageText` with `parse_mode: "HTML"` | 4,096 |
| `slack-markdown` | Slack `markdown_text` on `chat.postMessage`, `chat.update` or `chat.appendStream` (not `text`/mrkdwn, not with `blocks`) | 12,000 |
| `slack-mrkdwn` | Slack legacy mrkdwn, where a `markdown` block cannot go: `section`/`context` text, attachments, `chat.postMessage` `text`. Not measured in Slack yet | 3,000 |
| `github-markdown` | GitHub issue/PR comment or body | 65,536 |
| `notion-markdown` | Notion page body (Notion-flavored Markdown) | 65,536 |
| `obsidian-markdown` | Obsidian note (a Markdown file in a vault); same text as `github-markdown` with wikilinks (`[[note]]`) left as written, not split unless you pass a limit | none |
| `plain` | Anywhere without formatting; fallback | 12,000 |
| `html` | Browser `innerHTML` (escaped; only http/https/mailto links) | none |
| `email-html` | Email HTML body: the `html` output plus inline table borders and wrapped code lines (mail clients drop `<style>`) | none |

Each returned part is one message. Send them in order.

## Pick the entry point

- **Node, Bun, Cloudflare Workers, browser, bundler** → `npm install @minjun0219/mdwire`. Under Vite add `vite-plugin-wasm`
  and `build.target: "esnext"`.
- **Rust** → `cargo add mdwire-core` (imported as `mdwire`).
- **Go** → `go get github.com/minjun0219/mdwire/go@latest`.
- **A screen that draws Markdown with `@lezer/markdown` or CodeMirror** → `@minjun0219/mdwire/lezer`:
  `parser.configure([GFM, koreanEmphasis])` makes that parser read emphasis the way mdwire does
  (`**설정(config)**을` becomes bold instead of showing asterisks). No WASM.
- **Python or anything else** → the CLI: `cargo install mdwire-cli`, or
  `go install github.com/minjun0219/mdwire/go/cmd/mdwire@latest`, or a binary from
  https://github.com/minjun0219/mdwire/releases.

## One finished answer

```ts
import { render } from "@minjun0219/mdwire";

for (const part of render(answer, "telegram-html")) {
  await bot.sendMessage(chatId, part, { parse_mode: "HTML" });
}
```

```python
import subprocess

out = subprocess.run(["mdwire", "--channel", "telegram-html"],
                     input=answer, capture_output=True, text=True, check=True).stdout
parts = out.split("\0")  # parts are NUL-separated
```

```go
parts := mdwire.Render(answer, mdwire.TelegramHTML)
```

```rust
let parts = mdwire::render(&answer, mdwire::Channel::TelegramHtml);
```

## What to ask the model for

Ask for standard Markdown. mdwire reads input as CommonMark/GFM and does not take an input-dialect option:
legacy Slack mrkdwn `*bold*` reads as italic and a single `~x~` stays literal. Prompt for `**bold**` and
`~~strike~~` instead.

## Streaming tokens

`push` returns only what is safe to send now and never rewrites it. Choose by how the channel updates:

```ts
import { Streamer } from "@minjun0219/mdwire";

// The channel redraws the whole message (Telegram editMessageText, Slack chat.update): accumulated output + preview().
const s = new Streamer("telegram-html");
let acc = "";
for await (const token of tokens) {
  acc += s.push(token);
  await edit(acc + s.preview()); // throttle edits; preview() draws held text as if the input ended here
}
acc += s.finish();
if (s.revised()) await edit(acc);
s.free();

// The channel only appends (Slack chat.appendStream): send each push() piece; never call preview().
const t = new Streamer("slack-markdown");
for await (const token of tokens) {
  const piece = t.push(token);
  if (piece) await append(piece);
}
await append(t.finish());
t.free();
```

Streaming does not split. If a streamed Telegram message can pass 4,096 characters, stream into the
message and, after `finish()`, send the final document again with `render` to get the parts.

## React

```tsx
import { Markdown, useMarkdownStream } from "@minjun0219/mdwire/react";

<Markdown text={answer} components={{ a: RouterLink }} />   // finished answer, no innerHTML
const { elements, push, finish } = useMarkdownStream();       // streaming: push(token), finish()
```

## Gotchas

- `renderWithReport` results, their `repairs`, and `Streamer` live in WASM memory: call `free()` (or `using`).
- `render` is enough when you do not need the repair report.
- `limit` below 256 is raised to 256; every part needs room to close and reopen markup.
- Telegram links bare text by itself: `README.md` or `lib.rs` as a URL (the extension is also a top-level domain),
  `@name`, `#tag`, `/command`. mdwire leaves this as is; text in backticks is not linked. To send without the link
  preview card, pass `link_preview_options: { is_disabled: true }` to `sendMessage` and `editMessageText`.
- Slack `chat.update` cannot turn a rich-text block into a table: the edit fails with `block_mismatch` (measured
  2026-12-19). So the `slack-markdown` preview holds a table's header line until its delimiter row arrives. An answer
  that starts with a table previews as an empty string at first; skip the send while the text is empty.
- The repair report (`renderWithReport`, `mdwire --report`) counts how often the model broke its own
  formatting — useful to log per answer. `guessedPair` counts emphasis mdwire paired by a guess
  (`값**(합계)**를`); a non-zero count marks an answer worth a look.
