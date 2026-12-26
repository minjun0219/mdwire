//! Reading the output of a renderer that draws a page around the text (`--ignore-wrappers`).
//!
//! A browser renderer may put boxes, buttons and icons around what the author wrote. None of that is in the
//! source, so scored as it is, a correct page looks broken. This module takes the page parts out and leaves the
//! text and its markup.
//!
//! 글 둘레에 화면 부품을 그리는 렌더러의 출력을 읽는다(`--ignore-wrappers`).
//!
//! 브라우저 렌더러는 저자가 쓴 글 둘레에 상자, 버튼, 아이콘을 두를 수 있다. 원문에 없는 것들이라 그대로 채점하면
//! 멀쩡한 화면도 깨진 것으로 보인다. 이 모듈은 화면 부품을 걷어 내고 글과 그 마크업을 남긴다.

use crate::check::attr_names;
use crate::emphasis::parse_tag;

/// Boxes. The edge of one is a break in the text, so it reads as a newline.
/// 상자. 상자의 가장자리에서는 글이 끊기니 줄바꿈으로 읽는다.
const BOXES: &[&str] = &["div", "section", "figure"];

/// Tags let through on top of the channel's own. They are still checked for closing and for event attributes.
///
/// A button keeps its text: Streamdown draws a link as a `<button>`, and dropping the label would report the
/// link text as lost.
///
/// 채널이 받는 태그에 더해 통과시키는 태그. 닫혔는지와 이벤트 속성은 그래도 본다.
///
/// 버튼의 글자는 남긴다. Streamdown 은 링크를 `<button>` 으로 그려서, 글자까지 버리면 링크 텍스트가 사라진
/// 것으로 잡힌다.
pub(crate) const TAGS: &[&str] = &["div", "section", "figure", "button"];

/// What an icon is drawn with. Anything else inside an `<svg>` (a `<script>`, a link) keeps the whole of it.
/// 아이콘을 그리는 데 쓰는 태그. `<svg>` 안에 다른 것(`<script>`, 링크)이 있으면 통째로 남긴다.
const SHAPES: &[&str] = &[
    "svg", "g", "path", "circle", "ellipse", "line", "polyline", "polygon", "rect", "title", "desc", "defs",
    "clippath", "mask", "lineargradient", "radialgradient", "stop",
];

/// Drops every icon: an `<svg>` with its contents. One that never closes, or that could run a script, stays, so
/// that it is still reported.
/// 아이콘, 곧 `<svg>` 를 속까지 버린다. 닫히지 않았거나 스크립트를 돌릴 수 있는 것은 남겨서 그대로 신고되게 한다.
pub(crate) fn drop_icons(html: &str) -> String {
    let ch: Vec<char> = html.chars().collect();
    let mut out = String::with_capacity(html.len());
    let mut i = 0;
    while i < ch.len() {
        if let Some((name, false, end)) = tag_at(&ch, i) {
            if name == "svg" {
                if let Some(after) = close_of(&ch, end, "svg").filter(|&after| only_draws(&ch[i..after])) {
                    i = after;
                    continue;
                }
            }
        }
        out.push(ch[i]);
        i += 1;
    }
    out
}

/// Whether every tag is a shape and none carries an event attribute.
/// 태그가 모두 도형이고 이벤트 속성이 하나도 없는가.
fn only_draws(ch: &[char]) -> bool {
    let mut i = 0;
    while i < ch.len() {
        match tag_at(ch, i) {
            Some((name, _, end)) => {
                let tag = ch[i..end].iter().collect::<String>().to_ascii_lowercase();
                if !SHAPES.contains(&name.as_str()) || attr_names(&tag).iter().any(|a| a.starts_with("on")) {
                    return false;
                }
                i = end;
            }
            None => i += 1,
        }
    }
    true
}

/// Takes the wrapper tags off and puts back the line breaks a code block draws with CSS.
/// 둘러싼 태그를 벗기고, 코드 블록이 CSS 로 그리는 줄바꿈을 되돌려 놓는다.
pub(crate) fn unwrap(html: &str) -> String {
    let ch: Vec<char> = html.chars().collect();
    let mut out = String::with_capacity(html.len());
    let mut i = 0;
    while i < ch.len() {
        if let Some((name, closing, end)) = tag_at(&ch, i) {
            if TAGS.contains(&name.as_str()) {
                if BOXES.contains(&name.as_str()) {
                    out.push('\n');
                }
                i = end;
                continue;
            }
            if name == "pre" && !closing {
                if let Some(after) = close_of(&ch, end, "pre") {
                    out.extend(&ch[i..end]);
                    push_code(&ch[end..after], &mut out);
                    i = after;
                    continue;
                }
            }
        }
        out.push(ch[i]);
        i += 1;
    }
    out
}

/// Copies the inside of a `<pre>`, breaking the line after each line element.
///
/// Highlighters give every line a `<span>` of its own and leave the break to CSS. The same `<span>` also colors
/// single tokens, and a break there would split words. So a span counts as a line only when the outermost spans
/// hold all of the text: a block colored token by token has spaces or newlines between its spans.
///
/// `<pre>` 의 속을 옮기면서 줄 요소마다 줄을 바꾼다.
///
/// 하이라이터는 줄마다 `<span>` 을 두고 줄바꿈은 CSS 에 맡긴다. 같은 `<span>` 이 토큰 하나를 칠하는 데도 쓰여서,
/// 거기서 줄을 바꾸면 낱말이 갈린다. 그래서 가장 바깥 span 들이 글자를 모두 담고 있을 때만 줄로 본다. 토큰마다
/// 칠한 블록은 span 사이에 공백이나 줄바꿈이 있다.
fn push_code(ch: &[char], out: &mut String) {
    let mut plain = String::with_capacity(ch.len());
    let mut lines = String::with_capacity(ch.len());
    let mut all_in_spans = true;
    let mut depth = 0usize;
    let mut i = 0;
    while i < ch.len() {
        if let Some((name, closing, end)) = tag_at(ch, i) {
            let boxed = BOXES.contains(&name.as_str());
            if boxed {
                plain.push('\n');
                lines.push('\n');
            } else {
                plain.extend(&ch[i..end]);
                lines.extend(&ch[i..end]);
            }
            if name == "span" {
                depth = if closing { depth.saturating_sub(1) } else { depth + 1 };
                if closing && depth == 0 {
                    lines.push('\n');
                }
            }
            i = end;
            continue;
        }
        all_in_spans &= depth > 0;
        plain.push(ch[i]);
        lines.push(ch[i]);
        i += 1;
    }
    out.push_str(if all_in_spans { &lines } else { &plain });
}

fn tag_at(ch: &[char], at: usize) -> Option<(String, bool, usize)> {
    if ch[at] == '<' { parse_tag(ch, at) } else { None }
}

/// Where the text goes on after the tag that closes `name`, counting nested ones.
/// `name` 을 닫는 태그 다음 자리. 안에 겹친 같은 태그도 센다.
fn close_of(ch: &[char], from: usize, name: &str) -> Option<usize> {
    let mut depth = 1;
    let mut i = from;
    while i < ch.len() {
        match tag_at(ch, i) {
            Some((n, closing, end)) => {
                if n == name {
                    depth = if closing { depth - 1 } else { depth + 1 };
                    if depth == 0 {
                        return Some(end);
                    }
                }
                i = end;
            }
            None => i += 1,
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_lines_get_their_breaks_back() {
        let html = r#"<pre><code><span class="block"><span>const a</span></span><span class="block">b</span></code></pre>"#;
        assert!(unwrap(html).contains("const a</span></span>\n<span"), "{}", unwrap(html));
    }

    #[test]
    fn colored_tokens_do_not_split_words() {
        let html = "<pre><code><span>let</span> <span>foo</span><span>Bar</span>\n</code></pre>";
        assert_eq!(unwrap(html), html);
    }

    #[test]
    fn an_icon_goes_but_an_open_one_stays() {
        assert_eq!(drop_icons("a<svg><g><path></path></g></svg>b"), "ab");
        assert_eq!(drop_icons("a<svg><path>b"), "a<svg><path>b");
    }
}
