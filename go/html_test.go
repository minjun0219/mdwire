package mdwire

import (
	"strings"
	"testing"
	"unicode/utf8"
)

// innerHTML 로 들어가는 출력이다 — 러스트 쪽 html_output_is_safe_for_inner_html 과 같은 단언.
// 글자는 이스케이프하고, javascript: 링크는 글로 떨어뜨리고, 원문 태그는 속성을 버린 이름만 살린다.
func TestHTMLOutputIsSafeForInnerHTML(t *testing.T) {
	cases := [][2]string{
		{"1 < 2 & `a<b>`", "<p>1 &lt; 2 &amp; <code>a&lt;b&gt;</code></p>"},
		{"[나쁨](javascript:alert) [좋음](https://a.com)", `<p>나쁨 (javascript:alert) <a href="https://a.com">좋음</a></p>`},
		{"[메일](MAILTO:a@b.c)", `<p><a href="MAILTO:a@b.c">메일</a></p>`},
		{"[a](  JaVaScRiPt:x)", "<p>a (  JaVaScRiPt:x)</p>"},
		{`H<sub onclick="x()">2</sub>O`, "<p>H<sub>2</sub>O</p>"},
		{"<div>블록</div> <script>x</script>", "<p>블록 &lt;script&gt;x&lt;/script&gt;</p>"},
		{"**a<sub>b**c</sub>", "<p><strong>a<sub>b</sub></strong>c</p>"},
		{"```x\"onmouseover=\"alert(1)\ncode\n```", `<pre><code class="language-x&quot;onmouseover=&quot;alert(1)">code</code></pre>`},
	}
	for _, c := range cases {
		if got := strings.Join(Render(c[0], HTML), ""); got != c[1] {
			t.Errorf("%q\n  got  %q\n  want %q", c[0], got, c[1])
		}
	}
}

// 빈 줄로 띄운 목록(loose list)도 한 목록이다 — 러스트 쪽 html_nests_lists_by_indent.
func TestHTMLLooseListKeepsNesting(t *testing.T) {
	loose := strings.Join(Render("- a\n\n  - b\n\n- c", HTML), "")
	if !strings.HasPrefix(loose, "<ul><li>a") || !strings.Contains(loose, "<ul><li>b") ||
		!strings.HasSuffix(loose, "</li><li>c</li></ul>") || strings.Count(loose, "<ul>") != 2 {
		t.Fatalf("중첩이 빠졌다: %q", loose)
	}
	if got := strings.Join(Render("- a\n\n문단", HTML), ""); got != "<ul><li>a</li></ul>\n\n<p>문단</p>" {
		t.Fatalf("목록 뒤 문단: %q", got)
	}
}

// 스트리밍 누적본에 CloseOpen 을 붙이면 언제나 균형 잡힌 HTML 이다 — 러스트 쪽
// html_streaming_snapshot_is_always_balanced. 한 글자씩 흘리며 매번 잰다.
func TestHTMLStreamingSnapshotIsAlwaysBalanced(t *testing.T) {
	input := "## 제목\n\n문단 **굵게** 와 `코드`\n\n- 하나\n  - 둘 <sub>x</sub>\n- 셋\n\n> 인용\n\n```\nfence\n```\n| a | b |\n|---|---|\n| 1 | 2 |\n"
	s := NewStreamer(HTML)
	var acc []byte
	for _, r := range input {
		s.PushTo(string(r), &acc)
		snap := append([]byte(nil), acc...)
		s.CloseOpenTo(&snap)
		if !balancedHTML(string(snap)) {
			t.Fatalf("균형이 깨진 스냅숏: %s", snap)
		}
	}
	s.FinishTo(&acc)
	if want := strings.Join(Render(input, HTML), ""); string(acc) != want {
		t.Fatalf("스트리밍이 완성본과 다르다\n  got  %q\n  want %q", acc, want)
	}
}

func balancedHTML(s string) bool {
	var stack []string
	for {
		at := strings.IndexByte(s, '<')
		if at < 0 {
			return len(stack) == 0
		}
		end := strings.IndexByte(s[at:], '>')
		if end < 0 {
			return false
		}
		tag := s[at+1 : at+end]
		s = s[at+end+1:]
		name := strings.TrimPrefix(tag, "/")
		if i := strings.IndexFunc(name, func(r rune) bool { return !(r >= 'a' && r <= 'z' || r >= '0' && r <= '9') }); i >= 0 {
			name = name[:i]
		}
		if name == "br" || name == "hr" {
			continue
		}
		if strings.HasPrefix(tag, "/") {
			if len(stack) == 0 || stack[len(stack)-1] != name {
				return false
			}
			stack = stack[:len(stack)-1]
		} else {
			stack = append(stack, name)
		}
	}
}

// 한도는 호출자가 정한다 — 러스트 쪽 caller_limit_overrides_the_channel_limit.
func TestCallerLimitOverridesTheChannelLimit(t *testing.T) {
	long := strings.Repeat("가나다 ", 3000)
	if n := len(Render(long, Plain)); n != 1 {
		t.Fatalf("plain 기본 한도는 12,000 이다: %d 조각", n)
	}
	parts := RenderWith(long, Plain, Options{Limit: 4096}).Parts
	if len(parts) < 2 {
		t.Fatalf("나뉘어야 한다")
	}
	for _, p := range parts {
		if n := len([]rune(p)); n > 4096 {
			t.Fatalf("%d자 조각 — 한도 4096", n)
		}
	}
	input := "[문서](https://a.com/" + strings.Repeat("x", 300) + ")"
	if out := strings.Join(RenderWith(input, TelegramHTML, Options{Limit: MinLimit}).Parts, ""); strings.Contains(out, "<a href") {
		t.Fatalf("한도 256 에 300자 주소 링크: %s", out)
	}
}

// 조각마다 다시 여는 마크업이 출력을 불리지 않는다 — 러스트 쪽 reopened_markup_does_not_amplify_output.
// 주소가 한도의 절반쯤인 링크에 긴 글이 붙거나 원문 인라인 태그가 수천 겹이면 조각마다 마크업만 다시
// 열다 내용이 한 글자씩만 들어갔다(텔레그램 43KB → 241MB).
func TestReopenedMarkupDoesNotAmplifyOutput(t *testing.T) {
	link := func(url int) string {
		return "[" + strings.Repeat("a ", 20_000) + "](https://e.test/" + strings.Repeat("x", url) + ")"
	}
	cases := []struct {
		ch    Channel
		input string
		limit int
	}{
		{TelegramHTML, link(3000), 0},
		{TelegramHTML, link(4000), 0},
		{TelegramHTML, link(120), MinLimit},
		{SlackMrkdwn, link(2000), 0},
		{GithubMarkdown, strings.Repeat("<sub>", 8000) + strings.Repeat("a ", 20_000), 0},
		{GithubMarkdown, strings.Repeat("<sub>", 30) + strings.Repeat("a ", 2000), MinLimit},
	}
	for _, c := range cases {
		limit := c.limit
		if limit == 0 {
			limit = c.ch.Limit()
		}
		parts := RenderWith(c.input, c.ch, Options{Limit: c.limit}).Parts
		out := 0
		for _, p := range parts {
			n := utf8.RuneCountInString(p)
			if n > limit {
				t.Fatalf("%s: %d자 조각 — 한도 %d", c.ch.Name(), n, limit)
			}
			out += n
		}
		if in := utf8.RuneCountInString(c.input); out > in*2 {
			t.Fatalf("%s: 입력 %d자가 출력 %d자", c.ch.Name(), in, out)
		}
	}
	short := "[문서](https://e.test/" + strings.Repeat("x", 3000) + ")"
	if out := strings.Join(Render(short, TelegramHTML), ""); !strings.Contains(out, "<a href") {
		t.Fatalf("한 통에 들어가는 링크는 링크로 둔다: %.80s", out)
	}
}

// 브라우저 채널의 옵션 — 러스트 쪽 HtmlOptions 와 같은 답. 영값이 기본값이다.
func TestHTMLOptions(t *testing.T) {
	input := "첫 줄\n둘째 줄 ![고양이](https://a.com/c.png) [전화](tel:010) ![나쁨](javascript:x)"
	cases := []struct {
		name string
		o    HTMLOptions
		want string
	}{
		{"기본", HTMLOptions{},
			`<p>첫 줄<br>` + "\n" + `둘째 줄 <a href="https://a.com/c.png">고양이</a> 전화 (tel:010) 나쁨 (javascript:x)</p>`},
		{"공백 줄바꿈", HTMLOptions{LineBreaks: LineBreaksSpace},
			"<p>첫 줄\n" + `둘째 줄 <a href="https://a.com/c.png">고양이</a> 전화 (tel:010) 나쁨 (javascript:x)</p>`},
		{"이미지 불러오기", HTMLOptions{Images: ImagesLoad},
			`<p>첫 줄<br>` + "\n" + `둘째 줄 <img src="https://a.com/c.png" alt="고양이"> 전화 (tel:010) 나쁨 (javascript:x)</p>`},
		{"스킴 목록", HTMLOptions{Schemes: []string{"HTTPS", "tel"}},
			`<p>첫 줄<br>` + "\n" + `둘째 줄 <a href="https://a.com/c.png">고양이</a> <a href="tel:010">전화</a> 나쁨 (javascript:x)</p>`},
		// nil 이 아닌 빈 목록은 아무것도 받지 않는다.
		{"빈 목록", HTMLOptions{Schemes: []string{}},
			`<p>첫 줄<br>` + "\n" + `둘째 줄 고양이 (https://a.com/c.png) 전화 (tel:010) 나쁨 (javascript:x)</p>`},
	}
	for _, c := range cases {
		got := strings.Join(RenderWith(input, HTML, Options{HTML: c.o}).Parts, "")
		if got != c.want {
			t.Errorf("%s\n  got  %q\n  want %q", c.name, got, c.want)
		}
		// 스트리밍도 같은 답이다 — `!` 를 붙들어 `[` 를 기다린다.
		s := NewStreamerWith(HTML, Options{HTML: c.o})
		var acc []byte
		for _, r := range input {
			s.PushTo(string(r), &acc)
		}
		s.FinishTo(&acc)
		if string(acc) != c.want {
			t.Errorf("%s 스트리밍\n  got  %q\n  want %q", c.name, acc, c.want)
		}
	}
	// 대체 글의 `"` 는 속성을 깨지 않는다.
	o := Options{HTML: HTMLOptions{Images: ImagesLoad}}
	if got := strings.Join(RenderWith(`![a"b](https://x.y/z.png)`, HTML, o).Parts, ""); got != `<p><img src="https://x.y/z.png" alt="a&quot;b"></p>` {
		t.Errorf("대체 글 escape: %q", got)
	}
}

// <img>의 대체 글은 서식을 제거한 글자다 — 러스트 쪽 loaded_image_alt_is_plain_text.
func TestLoadedImageAltIsPlainText(t *testing.T) {
	o := Options{HTML: HTMLOptions{Images: ImagesLoad}}
	for _, c := range [][2]string{
		{"![**cat**](https://e.test/p.png)", "cat"},
		{"![a & <b>bold</b> \"q\" `x<y>`](https://e.test/p.png)", "a &amp; bold &quot;q&quot; x&lt;y&gt;"},
		{"![&lt;](https://e.test/p.png)", "&amp;lt;"},
		{"![<script>cat</script>](https://e.test/p.png)", "&lt;script&gt;cat&lt;/script&gt;"},
	} {
		want := `<p><img src="https://e.test/p.png" alt="` + c[1] + `"></p>`
		if got := strings.Join(RenderWith(c[0], HTML, o).Parts, ""); got != want {
			t.Fatalf("%q: got %q, want %q", c[0], got, want)
		}
		s := NewStreamerWith(HTML, o)
		var acc []byte
		for _, r := range c[0] {
			s.PushTo(string(r), &acc)
		}
		preview := string(acc) + s.Preview()
		s.FinishTo(&acc)
		if string(acc) != want || preview != want {
			t.Fatalf("%q: stream %q, preview %q, want %q", c[0], acc, preview, want)
		}
	}
	if got := strings.Join(RenderWith("![**cat**](javascript:x)", HTML, o).Parts, ""); got != "<p><strong>cat</strong> (javascript:x)</p>" {
		t.Fatal(got)
	}
}

// 스킴 판정은 링크마다 불린다 — 목록을 순회만 하고 할당하지 않는다.
func TestAllowedSchemeDoesNotAllocate(t *testing.T) {
	def := newVocab(HTML, Options{})
	custom := newVocab(HTML, Options{HTML: HTMLOptions{Schemes: []string{"https", "tel"}}})
	if !def.allowed("  HTTPS://a") || def.allowed("tel:1") || def.allowed("no-colon") ||
		!custom.allowed("Tel:1") || custom.allowed("http://a") {
		t.Fatal("스킴 판정이 틀렸다")
	}
	allocs := testing.AllocsPerRun(100, func() {
		def.allowed(" JavaScript:x")
		custom.allowed("mailto:a@b.c")
	})
	if allocs != 0 {
		t.Fatalf("스킴 판정이 할당한다: 회당 %.1f 회", allocs)
	}
}

// withoutStyles removes every ` style="…"` attribute — what is left of email output must be the
// browser output.
// withoutStyles 는 ` style="…"` 속성을 모두 걷는다 — 메일 출력에서 걷고 남은 것은 브라우저 출력과 같아야 한다.
func withoutStyles(s string) string {
	var b strings.Builder
	for {
		at := strings.Index(s, ` style="`)
		if at < 0 {
			b.WriteString(s)
			return b.String()
		}
		b.WriteString(s[:at])
		v := s[at+len(` style="`):]
		s = v[strings.IndexByte(v, '"')+1:]
	}
}

// The email channel only adds inline styles to the browser output — the same assertions as the
// Rust side's email_html_is_html_plus_inline_styles. An aligned cell still carries one style.
// 메일 채널은 브라우저 출력에 인라인 스타일만 더한다 — 러스트 쪽 email_html_is_html_plus_inline_styles 와
// 같은 단언이다. 정렬 칸에도 style 은 하나뿐이다.
func TestEmailHTMLIsHTMLPlusInlineStyles(t *testing.T) {
	input := "## 제목\n\n문단 **굵게** [링크](https://a.test) ![그림](https://a.test/p.png)\n\n- 하나\n- 둘\n\n> 인용\n\n```ts\nconst x = 1;\n```\n\n| a | b | c |\n|:--|--:|:-:|\n| 1 | 2 | 3 |\n"
	email := strings.Join(Render(input, EmailHTML), "")
	if got, want := withoutStyles(email), withoutStyles(strings.Join(Render(input, HTML), "")); got != want {
		t.Fatalf("스타일을 걷은 메일 출력이 html 과 다르다\n  got  %q\n  want %q", got, want)
	}
	const cell = "border:1px solid #d0d7de;padding:4px 8px"
	for _, want := range []string{
		`<table style="border-collapse:collapse">`,
		`<th style="` + cell + `">a</th>`,
		`<td style="` + cell + `;text-align:right">2</td>`,
		`<td style="` + cell + `;text-align:center">3</td>`,
		`<pre style="white-space:pre-wrap"><code class="language-ts">`,
	} {
		if !strings.Contains(email, want) {
			t.Fatalf("%q 가 없다: %s", want, email)
		}
	}
	for _, tag := range strings.Split(email, "<") {
		if strings.Count(tag, "style=") > 1 {
			t.Fatalf("style 이 둘인 태그: <%s", tag)
		}
	}
	// Email is one message, so a limit does not split it.
	// 메일도 한 통이라 한도를 주어도 나누지 않는다.
	if parts := RenderWith(strings.Repeat("가나다 ", 5000), EmailHTML, Options{Limit: 300}).Parts; len(parts) != 1 {
		t.Fatalf("메일 출력이 %d 조각으로 나뉘었다", len(parts))
	}
}
