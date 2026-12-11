// Package mdwire safely delivers agent-written markdown to chat channels.
//
// It is a Go port of the Rust core (crates/mdwire-core). **The corpus is the
// source of truth**: both implementations must pass the same corpus/cases, and
// when their rules disagree, the corpus decides. It depends only on the
// standard library.
package mdwire

import "math"

// Channel is an output channel. Each channel accepts a different syntax, and
// the narrower output decides the parsing scope.
type Channel int

const (
	// TelegramHTML is Telegram parse_mode=HTML. 9 allowed tags, no tables or
	// headings, 4096 characters.
	TelegramHTML Channel = iota
	// SlackMarkdown is Slack markdown_text. Slack converts standard markdown
	// itself. 12,000 characters.
	SlackMarkdown
	// Plain strips all markup. The fallback path.
	Plain
	// GithubMarkdown is a GitHub comment or PR body (GFM). 65,536 characters.
	// It emits the same markdown as Slack, but escapes the two characters GFM
	// reads as syntax (`~` `<`). Placed last so existing values do not shift.
	GithubMarkdown
	// HTML is an HTML fragment for the browser. Headings, lists, tables and
	// code blocks are drawn as tags. No limit.
	//
	// It assumes the output goes straight into innerHTML: all text is escaped,
	// raw HTML from the source survives only as inline tags with attributes
	// dropped, and only http(s) and mailto links become <a>. Appending
	// Streamer.CloseOpen to the accumulated stream output makes it safe to
	// insert as is. Placed last so existing values do not shift.
	HTML
	// NotionMarkdown is a Notion page body (Notion-flavored Markdown). Four
	// heading levels. It emits the same markdown as GitHub, but strips inline
	// HTML that Notion cannot render and writes autolinks as [url](url).
	// Notion renders emphasis directly before a Korean particle as is, so it
	// is not turned into <strong>. Placed last so existing values do not shift.
	NotionMarkdown
	// ObsidianMarkdown is an Obsidian note (a Markdown file in a vault). It
	// emits the same markdown as GitHub, so a `~` written as a character is
	// escaped — Obsidian notes were reported to break on it too (not measured
	// in Obsidian yet). Wikilinks ([[note]], ![[file]]) are left as written,
	// since what is inside is a note or file name. It has no limit: a note is
	// a file, not a message, so it is not split unless Options.Limit is set.
	// Placed last so existing values do not shift.
	ObsidianMarkdown
	// SlackMrkdwn is Slack's legacy mrkdwn — the text of section and context
	// blocks, attachments, and chat.postMessage text, where a markdown block
	// cannot go. 3,000 characters (a section text). Bold is *, italic _,
	// strikethrough ~, links <url|text>, and & < > are written as entities. No
	// headings or tables: a heading becomes a bold line and a table a
	// fixed-width block, as in Telegram. Emphasis is closed and reopened on
	// every line, and a zero-width space separates a marker from a letter it
	// touches (*마통*이), since mrkdwn reads a marker only at a word boundary.
	// Not measured in Slack yet. Placed last so existing values do not shift.
	SlackMrkdwn
	// EmailHTML is an HTML body for email. The same output as HTML — same
	// escaping, schemes and HTMLOptions — except that tables and code blocks
	// carry inline styles, since mail clients drop <style>. Only what keeps
	// the structure readable: cell borders and padding, and
	// white-space:pre-wrap so long code lines wrap in clients that do not
	// wrap them on their own (the Gmail iOS app already does). Colors and
	// fonts are left to the sender. No limit — an email is one message.
	// Placed last so existing values do not shift.
	EmailHTML
)

// Channels returns every output channel. The corpus and the harness iterate
// over this list.
func Channels() []Channel {
	return []Channel{TelegramHTML, SlackMarkdown, SlackMrkdwn, GithubMarkdown, NotionMarkdown, ObsidianMarkdown, Plain, HTML, EmailHTML}
}

// Name returns the name used for corpus directories and CLI arguments. It is
// the canonical string form of a channel.
func (c Channel) Name() string {
	switch c {
	case TelegramHTML:
		return "telegram-html"
	case SlackMarkdown:
		return "slack-markdown"
	case SlackMrkdwn:
		return "slack-mrkdwn"
	case GithubMarkdown:
		return "github-markdown"
	case NotionMarkdown:
		return "notion-markdown"
	case ObsidianMarkdown:
		return "obsidian-markdown"
	case HTML:
		return "html"
	case EmailHTML:
		return "email-html"
	default:
		return "plain"
	}
}

// ParseChannel looks up a channel by name. The second result is false if
// there is no such channel.
func ParseChannel(name string) (Channel, bool) {
	for _, c := range Channels() {
		if c.Name() == name {
			return c, true
		}
	}
	return 0, false
}

// Limit returns the channel's message length limit in characters. Splitting
// is based on it.
func (c Channel) Limit() int {
	switch c {
	case TelegramHTML:
		return 4096
	case SlackMrkdwn:
		// section 블록 text 의 한도다(슬랙 Block Kit 문서). context 원소의 한도는 확인하지 않았다.
		return 3000
	case GithubMarkdown:
		// 코멘트 본문의 한도다. 넘기면 API 가 422 로 거절한다("Body is too long").
		return 65_536
	case NotionMarkdown:
		// 재지 않았다. 페이지 하나의 본문이라 GitHub 과 같은 값을 둔다 — 러스트 쪽과 같다.
		return 65_536
	case ObsidianMarkdown:
		// 노트는 메시지가 아니라 파일이다 — 한도가 없어 나누지 않는다. 호출자가 한도를 주면 따른다.
		return math.MaxInt
	case HTML, EmailHTML:
		// Browsers have no message limit, and email is one message too, so neither is split.
		// 브라우저에는 메시지 한도가 없고, 메일도 한 통이라 둘 다 나누지 않는다.
		return math.MaxInt
	}
	return 12_000
}
