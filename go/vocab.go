package mdwire

import (
	"strings"
	"unicode"
	"unicode/utf8"
)

// 채널별 출력 어휘.
//
// 파서는 채널을 모른다. 무엇을 어떻게 적을지만 여기서 갈린다. 채널을 늘릴 때 손대는 곳이
// 이 파일이어야 한다 — SPEC 4절·8절의 표가 코드에 대응하는 방식이다.

// emph 는 인라인 강조의 종류다.
type emph int

const (
	emphBold emph = iota
	emphItalic
	emphStrike
	emphCode
	// emphTag 부터는 원문에 적힌 인라인 HTML 태그다 — emphTag + inlineTags 의 번호. 태그를 그리는
	// 채널(html · GitHub)에서 강조와 같은 스택에 올려 짝과 중첩을 맞춘다.
	emphTag
)

// tagEmph 는 inlineTags 의 t 번 태그를 강조 스택에 올릴 값이다.
func tagEmph(t int) emph { return emphTag + emph(t) }

// inlineTags 는 살려 둘 수 있는 인라인 태그다 — 이름, 여는 태그, 닫는 태그. 속성은 버리고 이
// 모양으로 다시 쓴다. <br> 은 짝이 없어 따로 다룬다. GitHub 이 받는 것만 — font 는 새니타이저가 지운다.
var inlineTags = [16][3]string{
	{"sub", "<sub>", "</sub>"},
	{"sup", "<sup>", "</sup>"},
	{"b", "<b>", "</b>"},
	{"strong", "<strong>", "</strong>"},
	{"i", "<i>", "</i>"},
	{"em", "<em>", "</em>"},
	{"u", "<u>", "</u>"},
	{"s", "<s>", "</s>"},
	{"strike", "<strike>", "</strike>"},
	{"del", "<del>", "</del>"},
	{"code", "<code>", "</code>"},
	{"span", "<span>", "</span>"},
	{"small", "<small>", "</small>"},
	{"mark", "<mark>", "</mark>"},
	{"kbd", "<kbd>", "</kbd>"},
	{"ins", "<ins>", "</ins>"},
}

// vocab 은 채널 하나의 출력 어휘와 정책이다.
type vocab struct {
	channel Channel
	// limit 은 한 조각의 한도다. 채널 기본값이거나 Options.Limit 이다.
	limit int
	// 브라우저 채널의 정책. 스킴 목록은 슬라이스라 표 칸마다 어휘를 복사해도 목록은 한 벌이다.
	br         bool
	loadImages bool
	schemes    []string
	// email emits EmailHTML: channel is HTML and this adds the inline styles.
	// email 은 메일 채널이다. channel 은 HTML 로 두고, 이 값이 인라인 스타일을 더한다.
	email bool
}

// Inline styles for email — the same values as the Rust side. Mail clients drop <style>, and a table
// with no borders reads as words run together, so only what keeps the structure readable goes in.
// 메일용 인라인 스타일 — 러스트 쪽과 같은 값이다. 메일 클라이언트는 <style> 을 버리고, 테두리 없는
// 표는 칸이 붙은 글자로 읽힌다. 그래서 구조가 읽히는 데 필요한 것만 넣는다.
const (
	emailTableStyle = "border-collapse:collapse"
	emailCellStyle  = "border:1px solid #d0d7de;padding:4px 8px"
	emailPreStyle   = "white-space:pre-wrap"
)

// newVocab 은 옵션으로 만든다. 한도가 0 이면 채널 기본값, 음수는 1 로 올린다.
func newVocab(ch Channel, o Options) vocab {
	// Email is the browser output plus styles, so every rule written for HTML applies as is.
	// 메일은 브라우저 출력에 스타일을 더한 것이라, HTML 로 적힌 규칙이 그대로 걸린다.
	email := ch == EmailHTML
	if email {
		ch = HTML
	}
	limit := o.Limit
	switch {
	// 브라우저 채널은 나누지 않는다 — 분할기가 <p>·<ul> 을 여닫지 않는다.
	case limit == 0 || ch == HTML:
		limit = ch.Limit()
	case limit < MinLimit:
		limit = MinLimit
	}
	return vocab{
		channel:    ch,
		limit:      limit,
		br:         o.HTML.LineBreaks == LineBreaksBR,
		loadImages: o.HTML.Images == ImagesLoad,
		schemes:    o.HTML.Schemes,
		email:      email,
	}
}

// defaultSchemes 는 목록을 안 줬을 때 받는 스킴이다.
var defaultSchemes = [...]string{"http", "https", "mailto"}

// allowed 는 브라우저에서 눌러도(불러와도) 되는 주소인가다 — 허용 스킴만. 대소문자·앞 공백으로
// 숨긴 JavaScript: 도 스킴이 달라 걸러진다. 목록을 순회만 한다 — 링크마다 불리니 할당하지 않는다.
func (v vocab) allowed(url string) bool {
	u := strings.TrimLeftFunc(url, unicode.IsSpace)
	colon := strings.IndexByte(u, ':')
	if colon < 0 {
		return false
	}
	scheme := u[:colon]
	if v.schemes == nil {
		for _, s := range defaultSchemes {
			if eqFoldASCII(scheme, s) {
				return true
			}
		}
		return false
	}
	for _, s := range v.schemes {
		if eqFoldASCII(scheme, s) {
			return true
		}
	}
	return false
}

// tablesNative 는 채널이 표를 직접 그리는가다. 그리면 고정폭으로 내리는 것이 손해다 —
// 슬랙 markdown_text 는 표준 마크다운 표를 네이티브로 그린다. GitHub 은 GFM 표가 원래 문법이다.
func (v vocab) tablesNative() bool { return v.isMarkdown() || v.isHTML() }

// previewHoldsTableHead reports whether a preview holds a table's header line until the delimiter
// row arrives. Slack's chat.update rejects an edit that turns a line already stored as text into a
// table (block_mismatch, SPEC 8.3).
//
// previewHoldsTableHead 는 미리보기가 구분선이 올 때까지 표의 머리글 줄을 붙드는가다. 슬랙
// chat.update 는 이미 글로 저장된 줄을 표로 바꾸는 편집을 거절한다(block_mismatch, SPEC 8.3).
func (v vocab) previewHoldsTableHead() bool { return v.channel == SlackMarkdown }

// xmlTables 는 표를 노션 <table> 로 내는가다. 파이프 표로 내면 칸 안의 | 가 칸을 가른다.
func (v vocab) xmlTables() bool { return v.channel == NotionMarkdown }

// isHTML 은 브라우저용 HTML 채널인가다. 블록까지 태그로 그린다(<p> <h2> <ul> <table>).
func (v vocab) isHTML() bool { return v.channel == HTML }

// htmlOut 은 출력이 HTML 이라 글자를 escape 해야 하는가다. 텔레그램과 브라우저.
func (v vocab) htmlOut() bool { return v.channel == TelegramHTML || v.channel == HTML }

// isMrkdwn 은 슬랙 레거시 mrkdwn 인가다. 마커는 마크다운처럼 쓰지만 글자는 HTML 처럼 엔티티로 적는다.
func (v vocab) isMrkdwn() bool { return v.channel == SlackMrkdwn }

// entities 는 & < > 를 엔티티로 적는가다. HTML 로 가는 채널과 mrkdwn 이다 — 슬랙 문서가 mrkdwn 의 이
// 세 글자를 제어 문자로 보고 엔티티로 쓰라고 한다(< 는 링크와 멘션을 연다). 코드 안도 같다.
func (v vocab) entities() bool { return v.htmlOut() || v.isMrkdwn() }

// decodesEntities reports whether entity references in the text are turned into characters here. These
// channels do not read Markdown again, so `&lt;` would reach the reader as those four letters. Markdown
// channels get the reference as written; their renderer decodes it.
//
// decodesEntities 는 본문의 엔티티 참조를 여기서 글자로 푸는가다. 이 채널들은 마크다운을 다시 읽지 않아서
// `&lt;` 가 네 글자 그대로 독자에게 보인다. 마크다운 채널에는 쓴 그대로 넘긴다 — 그쪽 렌더러가 푼다.
func (v vocab) decodesEntities() bool { return v.entities() || v.isPlain() }

// lineBreak 는 블록 안의 줄바꿈이다. 브라우저는 \n 을 공백으로 접으므로 <br> 을 앞에 둔다 —
// 다른 채널이 다 줄바꿈을 살리니 같은 글이 같은 모양으로 보이게.
func (v vocab) lineBreak() string {
	if v.isHTML() && v.br {
		return "<br>\n"
	}
	return "\n"
}

// isMarkdown 은 마크다운을 그대로 내보내는 채널인가다.
func (v vocab) isMarkdown() bool {
	return v.channel == SlackMarkdown || v.channel == GithubMarkdown || v.channel == NotionMarkdown ||
		v.channel == ObsidianMarkdown
}

// githubRules 는 GitHub 의 규칙으로 적는 채널인가다 — GitHub 과 옵시디언. 옵시디언에서도 물결이
// 깨진다는 제보(2026-10-16)를 GitHub 에서 잰 고장과 같은 것으로 본다. 옵시디언에서는 아직 재지 않았다 —
// 러스트 쪽 github_rules.
func (v vocab) githubRules() bool {
	return v.channel == GithubMarkdown || v.channel == ObsidianMarkdown
}

// wikilinks 는 옵시디언의 위키링크(`[[노트]]`, `![[첨부]]`)를 손대지 않고 내보내는 채널인가다. 안은
// 노트·첨부의 이름이라 이스케이프하면 이름이 달라진다 — 러스트 쪽 wikilinks.
func (v vocab) wikilinks() bool { return v.channel == ObsidianMarkdown }

// isPlain 은 마크업 문법 자체가 없는 채널인가다. 강조도 표도 글자로 내려앉는다.
func (v vocab) isPlain() bool { return v.channel == Plain }

func (v vocab) open(e emph) string {
	if e >= emphTag {
		return inlineTags[e-emphTag][1]
	}
	switch v.channel {
	case TelegramHTML:
		switch e {
		case emphBold:
			return "<b>"
		case emphItalic:
			return "<i>"
		case emphStrike:
			return "<s>"
		default:
			return "<code>"
		}
	case Plain:
		return ""
	case HTML:
		return v.openHTML(e)
	case SlackMrkdwn:
		switch e {
		case emphBold:
			return "*"
		case emphItalic:
			return "_"
		case emphStrike:
			return "~"
		default:
			return "`"
		}
	default:
		switch e {
		case emphStrike:
			return "~~"
		case emphBold:
			return "**"
		case emphItalic:
			// 기울임은 `_` 가 아니라 `*` 다. 슬랙 markdown_text 는 `_기울임_가` 를 글자 그대로
			// 두고 `*기울임*가` 는 기울인다(실측 2026-09-22, CommonMark 의 단어 안 `_` 규칙).
			return "*"
		default:
			return "`"
		}
	}
}

// htmlEmphasis 는 마크다운 마커를 채널이 못 읽는 자리에서 태그로 낼 수 있는가다. GitHub 만 그렇다 —
// 인라인 HTML 을 그리고, 마커와 달리 flanking 을 안 따진다. 옵시디언은 GitHub 의 규칙을 따른다
// (옵시디언이 그리는지는 재지 않았다).
func (v vocab) htmlEmphasis() bool { return v.githubRules() }

// joinerEmphasis 는 마커가 못 읽히는 자리에서 마커 안쪽에 워드 조이너를 끼우는가다. 슬랙만 —
// 태그를 못 쓰고, 조이너를 끼우면 그 짝을 강조로 읽는다(실측 2026-10-01).
func (v vocab) joinerEmphasis() bool { return v.channel == SlackMarkdown }

// keepsBr 는 원문의 <br> 을 그대로 두는가다(칸 안이든 밖이든). 노션만 — 한 블록 안의 줄바꿈으로
// 그린다. \n 으로 바꾸면 인용이 둘로 갈리고 강조가 줄을 넘는다.
func (v vocab) keepsBr() bool { return v.channel == NotionMarkdown }

// lineEmphasis 는 강조를 줄마다 닫고 다시 여는가다. 노션은 줄을 넘는 마커의 짝을 못 맞춘다. mrkdwn 도
// 줄마다 닫는다 — 줄을 넘는 짝을 그리는지 재지 않았는데, 줄마다 닫은 모양은 어느 쪽이든 같은 범위로 그려진다.
func (v vocab) lineEmphasis() bool { return v.channel == NotionMarkdown || v.channel == SlackMrkdwn }

func (v vocab) openHTML(e emph) string {
	if e >= emphTag {
		return inlineTags[e-emphTag][1]
	}
	switch e {
	case emphBold:
		return "<strong>"
	case emphItalic:
		return "<em>"
	case emphStrike:
		return "<del>"
	default:
		return "<code>"
	}
}

func (v vocab) closeHTML(e emph) string {
	if e >= emphTag {
		return inlineTags[e-emphTag][2]
	}
	switch e {
	case emphBold:
		return "</strong>"
	case emphItalic:
		return "</em>"
	case emphStrike:
		return "</del>"
	default:
		return "</code>"
	}
}

func (v vocab) close(e emph) string {
	if e >= emphTag {
		return inlineTags[e-emphTag][2]
	}
	if v.channel == HTML {
		return v.closeHTML(e)
	}
	if v.channel == TelegramHTML {
		switch e {
		case emphBold:
			return "</b>"
		case emphItalic:
			return "</i>"
		case emphStrike:
			return "</s>"
		default:
			return "</code>"
		}
	}
	return v.open(e)
}

// escapeChar 는 글자 하나를 본문으로 적는다.
//
// GitHub 에서는 `~` 와 `<` 를 이스케이프한다(실측 2026-09-30, POST /markdown gfm). GFM 은 홑 `~` 도
// 취소선으로 읽어서 `약 ~40km, 5~6월` 의 `40km, 5` 가 그어지고, `Vec<T>` 의 `<T>` 는 HTML
// 태그로 읽혀 새니타이저가 지운다. 슬랙 markdown_text 는 둘 다 글자로 그려서 손대지 않는다.
func (v vocab) escapeChar(c rune, out *[]byte) {
	if v.escapes(c) {
		*out = append(*out, '\\')
	}
	if v.entities() {
		switch c {
		case '&':
			*out = append(*out, "&amp;"...)
			return
		case '<':
			*out = append(*out, "&lt;"...)
			return
		case '>':
			*out = append(*out, "&gt;"...)
			return
		}
	}
	// mrkdwn 에서는 글자 백틱이 붙어 런이 되지 않게 U+200B 로 뗀다. 이스케이프가 없어서, 되돌린 백틱
	// 런(```)이 줄 첫머리에 오면 슬랙이 코드 블록을 연다. 앞이 백틱일 때만 끼운다.
	if c == '`' && v.isMrkdwn() && len(*out) > 0 && (*out)[len(*out)-1] == '`' {
		*out = appendRune(*out, zeroWidthSpace)
	}
	*out = appendRune(*out, c)
}

// escapes 는 본문에 글자로 적을 때 역슬래시를 앞에 붙이는 글자인가다. 옵시디언은 GitHub 과 같은 셋이다.
func (v vocab) escapes(c rune) bool {
	switch v.channel {
	case GithubMarkdown, ObsidianMarkdown:
		return c == '~' || c == '<' || c == '*'
	case NotionMarkdown:
		// 노션은 마스킹 번호의 별표를 먹고 홀로 쓴 역슬래시를 지운다(실측 2026-10-01).
		return c == '*' || c == '\\'
	case SlackMarkdown:
		// 슬랙은 글자로 둔 별표를 CommonMark 로 다시 읽어 `x**(y)**z` 의 `**z 와 2**` 와 마스킹 번호의
		// `-****-` 를 굵게로 그렸다. `\*` 는 글자로 그린다(실측 2026-10-02).
		return c == '*'
	}
	return false
}

// codeChar 는 코드 안의 글자 하나를 적는다. 코드 안에서는 마크다운 이스케이프가 글자로 보인다 —
// 본문과 달리 `~` `<` 를 그대로 둔다. HTML 로 가는 채널만 escape 한다.
//
// mrkdwn 의 코드 스팬 안 백틱은 U+02CB(ˋ)로 쓴다. 코드 스팬은 첫 백틱에서 끝나고 울타리를 늘리는 문법도
// 없다 — 늘린 울타리(```)는 줄 첫머리에서 코드 블록을 연다. 모양이 닮은 글자로 바꾼다.
func (v vocab) codeChar(c rune, out *[]byte) {
	if c == '`' && v.isMrkdwn() {
		*out = appendRune(*out, '\u02CB')
		return
	}
	if v.entities() {
		v.escapeChar(c, out)
		return
	}
	*out = appendRune(*out, c)
}

// 이스케이프는 코드(펜스 본문·info·고정폭 표)를 적는다. 본문 글자는 escapeChar 다.
func (v vocab) escape(s string, out *[]byte) {
	// 대부분의 줄에는 이스케이프할 글자가 없다. 있을 때만 한 글자씩 간다.
	// mrkdwn 은 백틱 런도 뗀다(escapeChar) — 펜스 안의 ``` 줄이 블록을 닫지 않게.
	if !v.entities() || (!strings.ContainsAny(s, "&<>") && !(v.isMrkdwn() && strings.Contains(s, "``"))) {
		*out = append(*out, s...)
		return
	}
	for _, c := range s {
		v.escapeChar(c, out)
	}
}

// 링크를 만들 수 없는 자리에서도 렌더된 본문과 주소를 보존한다.
func (v vocab) unlinked(text, url string, out *[]byte) {
	*out = append(*out, text...)
	if url != "" && !escapedEq(text, url) {
		*out = append(*out, " ("...)
		if v.isMrkdwn() {
			// 주소도 본문이다 — `./_draft_.md` 의 `_` 가 기울임을 열지 않게 본문 글자와 같이 막는다. 바깥 강조
			// 안일 수 있어서 닫는 자리도 막는다. 러스트 쪽과 같다.
			prev := '('
			for k, c := range url {
				next := ')'
				if r, size := utf8.DecodeRuneInString(url[k+utf8.RuneLen(c):]); size > 0 {
					next = r
				}
				if a := mrkdwnAlike(c, prev, next, true); a != noChar {
					*out = appendRune(*out, a)
				} else {
					v.escapeChar(c, out)
				}
				prev = c
			}
		} else {
			v.escape(url, out)
		}
		*out = append(*out, ')')
	}
}

// makesAnchor 는 link 가 이 주소로 <a>를 내는가다. 차단된 스킴·한도를 넘는 주소는 글자로 내려간다.
func (v vocab) makesAnchor(url string) bool {
	switch v.channel {
	case TelegramHTML:
		return escapedLen(url)+len(`<a href=""></a>`) < v.limit
	case HTML:
		return v.allowed(url)
	case SlackMrkdwn:
		// 스킴이 있어야 슬랙이 링크로 만든다. 텔레그램처럼 한도를 넘는 주소는 링크로 내지 않는다.
		return (strings.Contains(url, "://") || strings.HasPrefix(url, "mailto:")) && escapedLen(url)+len("<|>") < v.limit
	}
	return false
}

// anchorFits 는 링크가 조각 경계를 넘을 때마다 다시 여는 몫이 감당할 만한가다 — 주소가 한도의 1/4
// 이하이거나, 링크 전체가 한 통에 들어가 경계를 많아야 한 번 넘는가. 주소도 길고 글도 길면 조각마다
// 여는 태그만 다시 쓰다 출력이 입력의 수천 배가 된다. makesAnchor 는 글을 보기 전에도 묻는 자리가
// 있어서 주소만 본다. 러스트 쪽 anchor_fits.
func (v vocab) anchorFits(text, url string) bool {
	var wrap int
	switch v.channel {
	case TelegramHTML:
		wrap = len(`<a href=""></a>`)
	case SlackMrkdwn:
		wrap = len("<|>")
	default:
		return true
	}
	open := escapedLen(url) + wrap
	return open <= v.limit/4 || open+utf8.RuneCountInString(text) <= v.limit
}

// link 는 링크를 적는다. 텍스트는 이미 렌더된 것을 받는다.
func (v vocab) link(text, url string, out *[]byte) {
	switch v.channel {
	case TelegramHTML:
		// 한도를 넘는 주소는 링크로 내지 않는다. 여는 태그 하나가 메시지를 다 차지하면
		// 조각을 아무리 나눠도 내용이 한 글자도 안 들어간다. 주소는 괄호에 넣어 글로
		// 내보낸다 — 링크는 죽어도 내용은 산다.
		if !v.makesAnchor(url) || !v.anchorFits(text, url) {
			v.unlinked(text, url, out)
			return
		}
		*out = append(*out, `<a href="`...)
		appendAttr(url, out)
		*out = append(*out, `">`...)
		*out = append(*out, text...)
		*out = append(*out, "</a>"...)
	case HTML:
		// innerHTML 로 들어가는 출력이라 스킴을 가린다. [x](javascript:…) 를 그대로 <a href> 로
		// 내면 누르는 순간 스크립트가 돈다. 안전한 스킴이 아니면 링크 없이 글과 주소만 낸다 —
		// 내용은 살린다.
		if !v.makesAnchor(url) {
			v.unlinked(text, url, out)
			return
		}
		*out = append(*out, `<a href="`...)
		appendAttr(url, out)
		*out = append(*out, `">`...)
		*out = append(*out, text...)
		*out = append(*out, "</a>"...)
	case SlackMrkdwn:
		// <주소|글> 이다. 스킴이 없는 주소(./a.md)와 한도를 넘는 주소는 글과 주소를 둔다(makesAnchor).
		// 주소 안의 | 는 글과 주소를 가르는 자리라 퍼센트로 쓰고, & < > 는 엔티티로 쓴다.
		if !v.makesAnchor(url) || !v.anchorFits(text, url) {
			v.unlinked(text, url, out)
			return
		}
		*out = append(*out, '<')
		for _, c := range url {
			if c == '|' {
				*out = append(*out, "%7C"...)
			} else {
				v.escapeChar(c, out)
			}
		}
		if !escapedEq(text, url) {
			*out = append(*out, '|')
			*out = append(*out, text...)
		}
		*out = append(*out, '>')
	case Plain:
		*out = append(*out, text...)
		if url != "" && url != text {
			*out = append(*out, " ("...)
			*out = append(*out, url...)
			*out = append(*out, ')')
		}
	default:
		// 텍스트가 주소 그대로면 오토링크다. `[url](url)` 보다 짧고 같은 뜻이다. 스킴이 있어야
		// 한다 — `<파일.md>` 는 오토링크가 아니라 꺾쇠 글자다.
		// 노션은 <url> 의 꺾쇠를 글자로 남긴다(실측) — 링크 문법으로 쓴다. 라벨은 노션이 마커로
		// 읽을 글자를 이스케이프하고, 주소의 괄호·공백은 퍼센트로 쓴다 — 러스트 쪽과 같다.
		if text == url && strings.Contains(url, "://") && v.channel == NotionMarkdown {
			*out = append(*out, '[')
			for _, c := range text {
				if strings.ContainsRune("\\*_~`[]$", c) {
					*out = append(*out, '\\')
				}
				*out = appendRune(*out, c)
			}
			*out = append(*out, "]("...)
			for _, c := range url {
				switch c {
				case '(':
					*out = append(*out, "%28"...)
				case ')':
					*out = append(*out, "%29"...)
				case ' ':
					*out = append(*out, "%20"...)
				default:
					*out = appendRune(*out, c)
				}
			}
			*out = append(*out, ')')
			return
		}
		if text == url && strings.Contains(url, "://") {
			*out = append(*out, '<')
			*out = append(*out, url...)
			*out = append(*out, '>')
			return
		}
		*out = append(*out, '[')
		*out = append(*out, text...)
		*out = append(*out, "]("...)
		*out = append(*out, url...)
		*out = append(*out, ')')
	}
}

// 실제 <img>의 대체 글만 일반 텍스트로 읽는다.
func (v vocab) loadsImage(url string) bool {
	return v.channel == HTML && v.loadImages && v.allowed(url)
}

// image 는 이미지 `![alt](url)`을 적는다. <img>는 일반 텍스트, 나머지는 렌더된 대체 글이다.
//
// 브라우저는 옵션이 ImagesLoad 이고 주소가 허용 스킴일 때만 <img> 로 불러온다 — 기본은
// 링크다(누르기 전에는 아무것도 안 불러온다). 텔레그램·plain 은 이미지 구문이 없어 링크로,
// 마크다운 채널은 `![alt](url)` 그대로 둔다(GitHub 은 그린다).
func (v vocab) image(alt, url string, out *[]byte) {
	switch v.channel {
	case HTML:
		if !v.loadsImage(url) {
			v.link(alt, url, out)
			return
		}
		*out = append(*out, `<img src="`...)
		appendAttr(url, out)
		*out = append(*out, `" alt="`...)
		appendAttr(alt, out)
		*out = append(*out, `">`...)
	case TelegramHTML, SlackMrkdwn, Plain:
		v.link(alt, url, out)
	default:
		*out = append(*out, '!')
		v.link(alt, url, out)
	}
}

// literal 은 역슬래시로 이스케이프된 글자를 내보낸다.
//
// 마크다운을 그대로 내보내는 채널에서는 이스케이프를 지키고 나간다. 벗겨서 맨몸 `*` 를 내보내면
// 저자가 글자로 쓴 별표가 그 채널에서 강조로 읽힌다. HTML 로 가는 채널은 마커라는 개념이
// 없으니 그냥 escape 한다.
func (v vocab) literal(c rune, out *[]byte) {
	// mrkdwn 에는 역슬래시 이스케이프가 없다 — \* 는 그대로 보인다.
	if v.htmlOut() || v.channel == Plain || v.isMrkdwn() {
		v.escapeChar(c, out)
		return
	}
	// 그 채널의 마크다운이 읽는 글자면 이스케이프를 지킨다. 강조 마커만 지키면 `\# 제목` 이 제목이
	// 되고 `\[x\](url)` 이 링크가 된다.
	// 노션은 $…$ 를 수식으로 읽어서 \$ 도 지킨다. GitHub 과 옵시디언도 $…$ 를 수식으로 적는다(두 곳의
	// 문서 — 재지는 않았다). 남겨 둔 \$ 는 어느 렌더러에서나 $ 로 그려지니 지켜서 잃는 것이 없다.
	//
	// `\&` is kept as well: without the backslash `\&copy;` turns into `©`.
	// `\&` 도 지킨다 — 역슬래시를 벗기면 `\&copy;` 가 `©` 로 바뀐다.
	if strings.ContainsRune("*_~`\\[]()#>|-+.!&", c) || (c == '$' && (v.channel == NotionMarkdown || v.githubRules())) {
		*out = append(*out, '\\')
		*out = appendRune(*out, c)
		return
	}
	v.escapeChar(c, out)
}

// bullet 은 불릿 마커다. SPEC 8절의 표.
func (v vocab) bullet() string {
	if v.isMarkdown() {
		return "- "
	}
	return "• "
}

func (v vocab) quotePrefix() string {
	if v.htmlOut() {
		return ""
	}
	return "> "
}

func (v vocab) quoteOpen() string {
	if v.htmlOut() {
		return "<blockquote>"
	}
	return ""
}

func (v vocab) quoteClose() string {
	if v.htmlOut() {
		return "</blockquote>"
	}
	return ""
}

// rule 은 구분선이다. 텔레그램에도 Plain 에도 구문이 없어 글자로 그린다.
func (v vocab) rule() string {
	if v.isMarkdown() {
		return "---"
	}
	if v.isHTML() {
		return "<hr>"
	}
	return "──────────"
}

// maxHeading 은 헤딩이 쓸 수 있는 가장 깊은 레벨이다. 구문이 없는 채널은 0.
func (v vocab) maxHeading() int {
	if v.channel == SlackMarkdown {
		// 슬랙 문서가 "모든 헤딩 레벨을 같은 크기로 그린다"고 적고 있다. 셋에서 끊는다.
		return 3
	}
	if v.channel == GithubMarkdown || v.channel == ObsidianMarkdown || v.channel == HTML {
		// GitHub 은 여섯 단계를 크기를 달리해 그린다. 옵시디언도 GitHub 을 따른다.
		return 6
	}
	if v.channel == NotionMarkdown {
		// 노션 헤딩은 네 단계다 — 다섯·여섯은 노션이 넷으로 바꾼다.
		return 4
	}
	return 0
}

// verbatimOpen 은 고정폭 블록을 연다. 표와 코드펜스가 같이 쓴다.
func (v vocab) verbatimOpen(info string, out *[]byte) {
	switch v.channel {
	case TelegramHTML, HTML:
		if v.email {
			*out = append(*out, `<pre style="`+emailPreStyle+`">`...)
		} else {
			*out = append(*out, "<pre>"...)
		}
		if lang := fenceLang(info); lang != "" {
			*out = append(*out, `<code class="language-`...)
			// 속성값이다 — `"` 까지 escape 한다. 안 하면 info 가 속성을 하나 더 끼워 넣는다.
			appendAttr(lang, out)
			*out = append(*out, `">`...)
		}
	case Plain:
	case SlackMrkdwn:
		// mrkdwn 펜스는 언어를 모른다 — info 를 적으면 코드 첫 줄로 보인다.
		*out = append(*out, "```"...)
	default:
		*out = append(*out, "```"...)
		*out = append(*out, info...)
	}
}

// fenceLang 은 코드펜스 info 에서 class 에 넣을 언어다 — 러스트 쪽 fence_lang. 첫 단어이고,
// 32자를 넘으면 언어 이름이 아니라서 버린다.
func fenceLang(info string) string {
	f := strings.Fields(info)
	if len(f) == 0 || utf8.RuneCountInString(f[0]) > 32 {
		return ""
	}
	return f[0]
}

// verbatimBodyNewline 은 여는 마크업과 첫 내용 줄 사이에 줄바꿈이 필요한가다.
// ``` 는 필요하고, <pre> 는 넣으면 빈 줄이 하나 생긴다.
func (v vocab) verbatimBodyNewline() bool {
	return v.channel != TelegramHTML && v.channel != Plain && v.channel != HTML
}

func (v vocab) verbatimClose(info string, out *[]byte) {
	switch v.channel {
	case TelegramHTML, HTML:
		if fenceLang(info) != "" {
			*out = append(*out, "</code>"...)
		}
		*out = append(*out, "</pre>"...)
	case Plain:
	default:
		*out = append(*out, "\n```"...)
	}
}

// appendAttr 는 속성값으로 escape 해서 적는다.
func appendAttr(s string, out *[]byte) {
	for _, c := range s {
		switch c {
		case '&':
			*out = append(*out, "&amp;"...)
		case '<':
			*out = append(*out, "&lt;"...)
		case '>':
			*out = append(*out, "&gt;"...)
		case '"':
			*out = append(*out, "&quot;"...)
		default:
			*out = appendRune(*out, c)
		}
	}
}

// eqFoldASCII 는 ASCII 대소문자만 무시하고 견준다. strings.EqualFold 는 유니코드 접기까지 해서
// 러스트의 eq_ignore_ascii_case 와 뜻이 다르다.
func eqFoldASCII(a, b string) bool {
	if len(a) != len(b) {
		return false
	}
	for i := 0; i < len(a); i++ {
		x, y := a[i], b[i]
		if 'A' <= x && x <= 'Z' {
			x += 'a' - 'A'
		}
		if 'A' <= y && y <= 'Z' {
			y += 'a' - 'A'
		}
		if x != y {
			return false
		}
	}
	return true
}

// escapedLen 은 이스케이프하고 나면 몇 글자가 되는가다. 재기만 하고 만들지는 않는다 —
// 스트리밍 경로에서 링크마다 문자열을 하나씩 더 만들 수는 없다.
func escapedLen(url string) int {
	n := 0
	for _, c := range url {
		switch c {
		case '&':
			n += 5
		case '<', '>':
			n += 4
		case '"':
			n += 6
		default:
			n++
		}
	}
	return n
}

// escapedEq 는 escape 한 주소가 이 텍스트와 같은가다. 만들지 않고 견준다.
func escapedEq(text, url string) bool {
	t := []rune(text)
	k := 0
	for _, c := range url {
		var esc string
		switch c {
		case '&':
			esc = "&amp;"
		case '<':
			esc = "&lt;"
		case '>':
			esc = "&gt;"
		case '"':
			esc = "&quot;"
		default:
			if k >= len(t) || t[k] != c {
				return false
			}
			k++
			continue
		}
		for _, e := range esc {
			if k >= len(t) || t[k] != e {
				return false
			}
			k++
		}
	}
	return k == len(t)
}

// appendRune 은 utf8.AppendRune 이다 — 이름만 짧게.
func appendRune(b []byte, c rune) []byte {
	if c < 0x80 {
		return append(b, byte(c))
	}
	var tmp [4]byte
	n := encodeRune(tmp[:], c)
	return append(b, tmp[:n]...)
}
