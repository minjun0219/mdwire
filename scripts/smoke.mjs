// npm 패키지가 실제로 도는지 본다. 빌드만으로는 경계 너머가 안 잡힌다.
// `mdwire` 로 부른다 — `exports` 맵을 거쳐야 진짜 소비자와 같은 길이다.
import { render, renderWithReport, limit, Streamer } from "@minjun0219/mdwire";
import { strict as assert } from "node:assert";

assert.equal(limit("telegram-html"), 4096);
assert.deepEqual(render("**굵게** 다", "telegram-html"), ["<b>굵게</b> 다"]);

const s = new Streamer("telegram-html");
let acc = "";
for (const chunk of ["**굵", "게** 이어", "서 `코드`"]) {
  acc += s.push(chunk);
  s.closeOpen();   // 중간 송출 경로가 죽지 않는지 — 돌려주는 값은 여기서 안 본다
}
acc += s.finish();
assert.equal(acc, "<b>굵게</b> 이어서 <code>코드</code>");

// 미리보기 — 붙든 강조를 닫아서 먼저 그린다. 끝나고 마지막 화면과 같으면 revised 는 거짓.
const p = new Streamer("telegram-html");
let pacc = p.push("앞 **굵");
assert.equal(pacc + p.preview(), "앞 <b>굵</b>");
pacc += p.push("게** 끝");
const shown = pacc + p.preview();
pacc += p.finish();
assert.equal(pacc, shown);
assert.equal(p.revised(), false);

// **append-only 계약.** `push` 가 돌려준 글은 확정분이다 — 뒤 조각이 앞 글을 고치지 않는다.
// 그래서 받은 대로 이어 붙이기만 하면(Slack `appendStream` 처럼 앞 글을 못 고치는 채널)
// 한 번에 렌더한 것과 같다. 깨진 입력(안 닫힌 강조·펜스)을 한 글자씩 흘려서 본다.
for (const channel of ["telegram-html", "slack-markdown", "slack-mrkdwn", "github-markdown", "notion-markdown", "obsidian-markdown", "plain", "html"]) {
  const input = "**굵게**는 먼저\n**안 닫힌 강조가\n다음 줄까지\n\n```ts\nconst a = 1;";
  const st = new Streamer(channel);
  let appended = "";
  for (const ch of input) appended += st.push(ch);
  appended += st.finish();
  assert.equal(appended, render(input, channel).join(""), `${channel}: 이어 붙인 것이 완성본과 다르다`);
}

// 입력 표기는 고르지 않는다 — 표준에서 벗어난 표기도 기본 읽기가 받는다.
assert.deepEqual(render("_기울임_ <https://x.io|링크>", "slack-markdown"), ["*기울임* [링크](https://x.io)"]);
// 한도는 호출자가 정한다 — plain 폴백을 텔레그램으로 보낼 때 4096.
const long = "가나다 ".repeat(3000);
assert.ok(render(long, "plain").length === 1, "plain 기본 한도는 12,000 이다");
// 옵시디언 노트는 파일이라 나누지 않는다. 홑 `~` 는 GitHub 과 같이 `\~` 로 낸다.
assert.ok(render(long.repeat(10), "obsidian-markdown").length === 1, "obsidian-markdown 은 나누지 않는다");
assert.deepEqual(render("약 ~40km, 5~6월", "obsidian-markdown"), ["약 \\~40km, 5\\~6월"]);
// 레거시 mrkdwn 은 `section` 텍스트 한도(3,000자)로 나누고, 마커·링크·엔티티를 그 문법으로 쓴다.
assert.deepEqual(render("**굵게** [문서](https://x.io?a=1&b=2)", "slack-mrkdwn"), ["*굵게* <https://x.io?a=1&amp;b=2|문서>"]);
assert.ok(render(long, "slack-mrkdwn").length > 1, "slack-mrkdwn 기본 한도는 3,000 이다");
const capped = render(long, "plain", { limit: 4096 });
assert.ok(capped.length > 1 && capped.every((p) => [...p].length <= 4096), "limit 을 넘는 조각이 있다");
assert.throws(() => render(long, "plain", { limit: 0 }), /limit/);
// A one-message destination such as an email passes `Infinity` to never split. Over the bound, the error names the range.
// 메일처럼 한 통으로 보내는 곳은 `Infinity` 로 나누지 않는다. 상한을 넘으면 오류가 범위를 알려 준다.
assert.equal(render(long.repeat(10), "plain", { limit: Infinity }).length, 1, "limit: Infinity 는 나누지 않는다");
assert.throws(() => render(long, "plain", { limit: Number.MAX_SAFE_INTEGER }), /from 1 to 4294967295, or Infinity/);
// Email gets the html output plus inline styles, since mail clients drop <style>.
// 메일은 html 출력에 인라인 스타일을 더한다 — 메일 클라이언트는 <style> 을 버린다.
assert.deepEqual(render("| a |\n|--:|\n| 1 |", "email-html"), [
  '<table style="border-collapse:collapse">\n<thead><tr><th style="border:1px solid #d0d7de;padding:4px 8px;text-align:right">a</th></tr></thead>\n<tbody><tr><td style="border:1px solid #d0d7de;padding:4px 8px;text-align:right">1</td></tr></tbody>\n</table>',
]);
const ms = new Streamer("telegram-html", { limit: 4096 });
assert.equal(ms.push("**굵") + ms.push("게**") + ms.finish(), "<b>굵게</b>");

// 정규화가 고친 것.
const report = renderWithReport("**영향 범위\n```ts\nconst a = 1;", "telegram-html");
assert.equal(report.parts.length, 1);
assert.equal(report.repairs.closedEmphasis, 1);
assert.equal(report.repairs.closedFence, 1);
// 채널에 맞춰 바꾼 것도 센다 — GitHub 의 `\~` 이스케이프.
assert.equal(renderWithReport("약 ~40km", "github-markdown").repairs.escapedChar, 1);
// 추측으로 짝지은 강조도 센다 — 여는 쪽이 막힌 `값**(합계)**를`.
assert.equal(renderWithReport("값**(합계)**를", "telegram-html").repairs.guessedPair, 1);
const rs = new Streamer("slack-markdown");
rs.push("**열고 안 닫힘");
rs.finish();
assert.equal(rs.repairs().closedEmphasis, 1);

assert.throws(() => render("x", "없는채널"), /unknown channel/);
console.log("npm 스모크 통과");

// ── 구조 출력(이벤트)과 React ────────────────────────────────────────────
// html 출력을 이벤트로 푼다. 코어가 낸 태그만 태그로 읽고, 속성은 코어가 내는 것만 담긴다.
import { toEvents } from "@minjun0219/mdwire/events";
const ev = toEvents(render("**굵게** 와 [링크](https://a.com) 1 < 2", "html").join(""));
assert.deepEqual(ev, [
  { type: "open", tag: "p", attrs: {} },
  { type: "open", tag: "strong", attrs: {} },
  { type: "text", text: "굵게" },
  { type: "close", tag: "strong" },
  { type: "text", text: " 와 " },
  { type: "open", tag: "a", attrs: { href: "https://a.com" } },
  { type: "text", text: "링크" },
  { type: "close", tag: "a" },
  { type: "text", text: " 1 < 2" },
  { type: "close", tag: "p" },
]);

// React — createElement 로만 세운다. 정적 렌더로 모양을 본다.
const { createElement } = await import("react");
const { renderToStaticMarkup } = await import("react-dom/server");
const { Markdown, toElements } = await import("@minjun0219/mdwire/react");
const md = (text, props = {}) => renderToStaticMarkup(createElement(Markdown, { text, ...props }));
assert.equal(md("## 제목\n\n- **하나**\n- 둘"), "<h2>제목</h2>\n\n<ul><li><strong>하나</strong>\n</li><li>둘</li></ul>");
// 스크립트가 도는 길은 없다 — 원문 태그의 속성은 버려지고, javascript: 는 링크가 아니다.
assert.equal(md('H<sub onclick="x()">2</sub>O [x](javascript:alert(1))'), "<p>H<sub>2</sub>O x (javascript:alert(1))</p>");
// 태그별로 컴포넌트를 갈아 끼운다 — 링크를 앱의 라우터 링크로.
const Link = ({ href, children }) => createElement("span", { "data-href": href }, children);
assert.equal(md("[문서](https://a.com/d)", { components: { a: Link } }), '<p><span data-href="https://a.com/d">문서</span></p>');
// 스트리밍 — 누적본 + closeOpen 을 그대로 요소로.
const hs = new Streamer("html");
const hacc = hs.push("> 인용이 **굵게 이어");
assert.equal(renderToStaticMarkup(createElement("div", null, ...toElements(hacc + hs.closeOpen()))), "<div><blockquote>인용이 </blockquote></div>");

// html 정책 — 이미지 불러오기와 스킴 목록. React 도 같은 목록으로 한 번 더 본다.
assert.equal(
  render("![c](https://a.com/c.png) [t](tel:1)", "html", { html: { images: "load", schemes: ["https", "tel"] } }).join(""),
  '<p><img src="https://a.com/c.png" alt="c"> <a href="tel:1">t</a></p>',
);
// React 19 의 정적 렌더는 이미지 앞에 `<link rel="preload">` 를 붙인다 — 본문만 본다.
assert.ok(
  md("![c](https://a.com/c.png) [t](tel:1)", { options: { html: { images: "load", schemes: ["https", "tel"] } } })
    .endsWith('<p><img src="https://a.com/c.png" alt="c"/> <a href="tel:1">t</a></p>'),
);
assert.throws(() => render("x", "html", { html: { images: "eager" } }), /images/);

// 서식이 있는 alt 때문에 이미지 태그가 글자로 분해되던 고장 — WASM → 이벤트 → React 전체 경로.
const imageText = '![**cat** & `x<y>` "q"](https://e.test/p.png)';
const imageOptions = { html: { images: "load" } };
const imageHtml = render(imageText, "html", imageOptions).join("");
assert.equal(imageHtml, '<p><img src="https://e.test/p.png" alt="cat &amp; x&lt;y&gt; &quot;q&quot;"></p>');
assert.deepEqual(toEvents(imageHtml), [
  { type: "open", tag: "p", attrs: {} },
  { type: "void", tag: "img", attrs: { src: "https://e.test/p.png", alt: 'cat & x<y> "q"' } },
  { type: "close", tag: "p" },
]);
assert.ok(md(imageText, { options: imageOptions }).endsWith('<p><img src="https://e.test/p.png" alt="cat &amp; x&lt;y&gt; &quot;q&quot;"/></p>'));
const imageStream = new Streamer("html", imageOptions);
let imageAcc = "";
for (const c of imageText) imageAcc += imageStream.push(c);
assert.equal(imageAcc + imageStream.preview(), imageHtml);
imageAcc += imageStream.finish();
assert.equal(imageAcc, imageHtml);
imageStream.free();

// 라벨 안의 링크를 겹치면 브라우저가 바깥 링크를 중간에서 닫는다. React도 한 앵커만 세운다.
const nestedLink = "[[**cat**](https://inner.test)](https://outer.test)";
const nestedHtml = '<p><a href="https://outer.test"><strong>cat</strong> (https://inner.test)</a></p>';
assert.equal(render(nestedLink, "html").join(""), nestedHtml);
assert.equal(md(nestedLink), nestedHtml);
