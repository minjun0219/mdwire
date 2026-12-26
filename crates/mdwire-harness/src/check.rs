//! 구현 중립 채점 — **기대 출력 없이도 재는 불변식**.
//!
//! 코퍼스 대조만으로는 자기채점이 된다. 기대 출력을 우리가 만들기 때문이다.
//! 여기 있는 규칙은 어느 구현의 출력에나 똑같이 적용된다. 그래서 다른 언어로 된 구현도
//! (`adapter::Command` 로 붙여서) 같은 잣대에 올릴 수 있고, 코퍼스에 없는 실제 문서로도
//! 잴 수 있다.
//!
//! 규칙의 우선순위는 실측이 정했다. **1순위는 강조 범위**다 — 실제 고장은 "강조가 안
//! 먹는 것"이 아니라 범위가 뒤집히는 것이었고, 그건 채널이 200 을 주기 때문에 아무도
//! 모르게 몇 달을 간다(`DESIGN.md`).

use crate::emphasis::{self, Mode, Span};
use crate::wrappers;
use std::collections::{HashMap, HashSet};
use mdwire::{width::str_width, Channel};

/// 불변식 하나.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    /// 입력에서 강조였던 구간이 출력에서도 같은 구간인가. **가장 중요한 규칙.**
    EmphasisRange,
    /// 변환되지 않은 마크다운 마커가 출력에 남았는가.
    StrayMarker,
    /// 연 태그를 닫았는가.
    UnclosedTag,
    /// 채널이 받지 않는 태그를 썼는가.
    DisallowedTag,
    /// 이스케이프되지 않은 `<`·`&` 가 있는가.
    RawHtmlChar,
    /// 조각 하나가 채널 한도를 넘는가.
    OverLimit,
    /// 고정폭 표의 열이 표시 폭 기준으로 맞는가.
    TableMisaligned,
    /// 입력이 비지 않았는데 출력이 비었는가.
    EmptyOutput,
    /// 입력에 있던 낱말이 출력에서 사라졌는가.
    TextLoss,
    /// 조각으로 흘려 받은 것을 이어 붙인 결과가 한 번에 렌더한 결과와 다른가.
    ///
    /// **append-only 계약의 채점이다.** 스트리밍이 돌려준 글은 확정분이라 뒤에서 고칠 수
    /// 없다 — 이어 붙인 것이 완성본과 같아야 앞 글을 못 고치는 채널(Slack `appendStream`)에
    /// 그대로 흘릴 수 있다. 스트리밍을 제공하는 구현만 잰다.
    StreamDiverged,
}

impl Rule {
    pub fn label(self) -> &'static str {
        match self {
            Rule::EmphasisRange => "강조 범위",
            Rule::StrayMarker => "남은 마커",
            Rule::UnclosedTag => "안 닫힌 태그",
            Rule::DisallowedTag => "허용 안 되는 태그",
            Rule::RawHtmlChar => "이스케이프 누락",
            Rule::OverLimit => "한도 초과",
            Rule::TableMisaligned => "표 열 어긋남",
            Rule::EmptyOutput => "빈 출력",
            Rule::TextLoss => "내용 손실",
            Rule::StreamDiverged => "스트리밍 불일치",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Finding {
    pub rule: Rule,
    pub detail: String,
}

impl std::fmt::Display for Finding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{}] {}", self.rule.label(), self.detail)
    }
}

/// 텔레그램이 받는 태그. `SPEC.md` 4절의 9개에, 다른 구현이 쓸 법한 동의어를 더했다 —
/// 우리 출력만 재는 것이 아니기 때문이다.
const TELEGRAM_TAGS: &[&str] = &[
    "b", "strong", "i", "em", "u", "ins", "s", "strike", "del", "code", "pre", "a", "blockquote",
    "tg-spoiler", "span",
];

/// 닫는 짝이 없는 HTML 요소. 열린 채로 두는 것이 정상이다.
///
/// 텔레그램은 이것들도 안 받으므로 "허용 안 되는 태그"로는 걸린다. 다만 그걸 다시
/// "안 닫혔다"로 세면 같은 사실을 두 번 신고하는 것이고, `<br>` 을 내보내는 구현이
/// 실제보다 나빠 보인다.
/// 브라우저 채널(`html`)이 내는 태그. 텔레그램 것에 블록 태그와 살려 두는 인라인 태그를
/// 더했다. 이 밖의 태그가 나오면 원문의 HTML 이 걸러지지 않고 샌 것이다.
const BROWSER_TAGS: &[&str] = &[
    "b", "strong", "i", "em", "u", "s", "strike", "del", "code", "pre", "a", "blockquote", "span",
    "p", "h1", "h2", "h3", "h4", "h5", "h6", "ul", "ol", "li", "table", "thead", "tbody", "tr",
    "th", "td", "hr", "br", "sub", "sup", "small", "mark", "kbd", "img", "ins",
];

/// 태그가 끝나면 낱말도 끝나는 블록 태그. 벗길 때 공백을 남긴다 — 표 칸 `<td>` 둘이
/// 맞붙어 두 낱말이 한 낱말로 읽히지 않게.
const BLOCK_TAGS: &[&str] = &[
    "p", "h1", "h2", "h3", "h4", "h5", "h6", "ul", "ol", "li", "table", "thead", "tbody", "tr",
    "th", "td", "hr", "br", "blockquote", "pre",
];

const VOID_TAGS: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param",
    "source", "track", "wbr",
];

/// 출력 조각 구분자. CLI 와 같은 규약이다(`SPEC.md` 5절).
pub const PART_SEPARATOR: char = '\0';

/// 입력과 출력을 견줘 불변식 위반을 모은다.
pub fn check(input: &str, output: &str, channel: Channel) -> Vec<Finding> {
    score(input, output, channel, false)
}

/// Like [`check`], but reads past the boxes, buttons and icons a browser renderer draws around the text. The
/// other channels have no page parts and are scored as usual.
pub fn check_ignoring_wrappers(input: &str, output: &str, channel: Channel) -> Vec<Finding> {
    score(input, output, channel, matches!(channel, Channel::Html | Channel::EmailHtml))
}

fn score(input: &str, output: &str, channel: Channel, ignore_wrappers: bool) -> Vec<Finding> {
    let mut findings = Vec::new();

    if !input.trim().is_empty() && output.trim().is_empty() {
        findings.push(Finding { rule: Rule::EmptyOutput, detail: "입력이 있는데 출력이 비었다".into() });
        return findings;
    }

    over_limit(output, channel, &mut findings);
    // Email output is the browser output plus inline styles, so it is held to the browser's rules.
    // 메일 출력은 브라우저 출력에 인라인 스타일을 더한 것이라 브라우저의 규칙으로 잰다.
    let channel = if channel == Channel::EmailHtml { Channel::Html } else { channel };
    // **`mrkdwn` 은 텔레그램 HTML 로 바꿔 놓고 텔레그램으로 잰다**(`mrkdwn` 모듈). 구조가 같고 강조·링크를
    // 적는 문법만 다르다. 강조는 줄마다 닫으니 원문 범위도 줄마다 잰다.
    let per_line = matches!(channel, Channel::NotionMarkdown | Channel::SlackMrkdwn);
    let html;
    let (output, channel) = if channel == Channel::SlackMrkdwn {
        html = crate::mrkdwn::as_telegram_html(output);
        (html.as_str(), Channel::TelegramHtml)
    } else {
        (output, channel)
    };
    // The tag rules read the page as it came, so an unclosed `<div>` or an `onclick` on an icon is still caught.
    // Every other rule reads it with the page parts taken off.
    // 태그 규칙은 화면을 나온 그대로 읽는다. 그래야 닫히지 않은 `<div>` 나 아이콘에 붙은 `onclick` 을 잡는다. 나머지
    // 규칙은 화면 부품을 벗긴 것을 읽는다.
    let tagged = output;
    let unwrapped;
    let output = if ignore_wrappers {
        unwrapped = wrappers::unwrap(&wrappers::drop_icons(output));
        unwrapped.as_str()
    } else {
        output
    };
    let marked = tags_as_markers(output, channel);
    emphasis_range(input, &marked, channel, per_line, &mut findings);
    stray_markers(input, &marked, channel, &mut findings);
    let allowed = match channel {
        Channel::TelegramHtml => Some(TELEGRAM_TAGS),
        Channel::Html => Some(BROWSER_TAGS),
        _ => None,
    };
    if let Some(allowed) = allowed {
        // **조각마다 따로 본다.** 조각 하나가 곧 메시지 하나다. 이어 붙여서 보면
        // 여는 태그와 닫는 태그가 서로 다른 메시지에 있어도 균형이 맞아 보인다.
        for part in tagged.split(PART_SEPARATOR) {
            html_tags(part, allowed, ignore_wrappers, &mut findings);
        }
    }
    // **노션 표는 조각마다 온전해야 한다.** 분할기는 태그를 모르고 줄로 끊어서, 표 하나가 두 조각에
    // 걸치면 앞은 `</table>` 없이 끝나고 뒤는 `<tr>` 로 시작한다 — 노션에는 XML 이 글자로 들어간다.
    if channel == Channel::NotionMarkdown {
        for part in output.split(PART_SEPARATOR) {
            if part.matches("<table header-row=").count() != part.matches("</table>").count() {
                findings.push(Finding { rule: Rule::UnclosedTag, detail: "조각 안에서 노션 표가 갈렸다".into() });
            }
        }
    }
    tables(input, output, channel, &mut findings);
    // 번호 목록의 번호는 브라우저 채널에서 `<ol>` 이 그린다 — 글자로 안 나온다.
    let input = if channel == Channel::Html {
        std::borrow::Cow::Owned(strip_list_numbers(input))
    } else {
        std::borrow::Cow::Borrowed(input)
    };
    text_loss(&input, output, &mut findings);
    findings
}

/// 입력의 낱말이 출력에 남아 있는가.
///
/// **"얼마나 충실하게 옮겼는가"의 가장 직접적인 잣대다.** 강조가 맞고 태그가 균형이
/// 맞아도 내용이 잘려 나가면 소용이 없다. 실제로 한도를 분할이 아니라 절단으로 다루는
/// 구현이 있고, 그건 다른 규칙에 하나도 안 걸리면서 뒤쪽을 통째로 버린다.
///
/// 낱말 단위로 보는 이유는 **표기 변화에 걸리지 않기 위해서**다. 불릿이 `-` 에서 `•` 로
/// 바뀌든 표가 다시 정렬되든 낱말은 그대로다.
fn text_loss(input: &str, output: &str, out: &mut Vec<Finding>) {
    // **출현 횟수까지 센다.** 집합으로 보면 한 번만 남아 있어도 통과라서, 같은 말이
    // 반복되는 문단이나 목록의 뒤쪽만 잘라 내는 구현을 놓친다.
    // **이스케이프는 맨 앞에서 푼다.** `\[` 는 대괄호 한 글자지 링크의 시작이 아니다.
    // 층마다 따로 가리면 `strip_urls` 는 링크로 보고 `bare` 는 글자로 보는 식으로
    // 어긋난다 — 양쪽 글을 같은 모양으로 만들어 놓고 시작한다.
    let input = resolve_escapes(input);
    // 조각 구분자는 살려 둔다 — 이음매를 만들 때 필요하다.
    let output = resolve_escapes(output);
    // `&lt;name&gt;` reaches the reader as `<name>`, so `lt` and `gt` are not words of the text. Both sides are
    // read the same way, because Markdown channels keep the reference and the others decode it.
    // `&lt;이름&gt;` 은 화면에서 `<이름>` 이라 `lt` 와 `gt` 는 본문 낱말이 아니다. 마크다운 채널은 참조를 두고
    // 나머지는 풀어서 내므로 양쪽을 같은 방법으로 읽는다.
    let input: &str = &resolve_references(&input);
    let output: &str = &resolve_references(&output);
    let joined = output.replace(PART_SEPARATOR, "\n");

    let mut have: HashMap<String, usize> = HashMap::new();
    for w in words(&bare(&strip_urls(&joined, Seam::Glue), Seam::Glue)) {
        *have.entry(w).or_default() += 1;
    }
    let seam = seam_words(output);

    let missing = missing_words(&prose_only(input, Seam::Glue), Seam::Glue, &have, &seam);
    if missing.is_empty() {
        return;
    }
    // **입력을 두 가지로 읽는다.** 링크를 걷어낸 자리에 경계가 남는지 아닌지는 채널이
    // 정한다 — `[안전 시트](주소)의` 를 텔레그램은 `안전 시트의` 로 붙여 내지만, 표
    // 안에서는 `안전 시트 (주소)의` 로 띄어서 낸다. 한쪽 읽기로만 보면 다른 쪽이
    // 통째로 거짓 경보가 된다. 둘 다에서 빠졌을 때만 손실로 센다.
    let split = missing_words(&prose_only(input, Seam::Split), Seam::Split, &have, &seam);
    // **두 읽기에서 모두 빠진 낱말만 손실로 센다.**
    //
    // 두 읽기는 낱말을 다르게 쪼갠다 — 붙여 읽은 `SQLite메타데이터` 는 띄어 읽으면
    // `SQLite` 와 `메타데이터` 다. 그래서 **경계 바로 옆의 낱말은 이 규칙이 못 잡는다**.
    // 부분 문자열로 느슨하게 견줘 봤더니 CJK 두 글자 조각이 아무 낱말에나 걸려서
    // 거짓 경보가 배로 늘었다(실측 9 → 45). 못 잡는 자리를 남기더라도 조용한 쪽을
    // 골랐다 — 절단은 경계와 무관하게 통째로 빠지므로 그대로 잡힌다.
    let missing: Vec<String> = missing.into_iter().filter(|w| split.contains(w)).collect();
    if missing.is_empty() {
        return;
    }

    let shown: Vec<&str> = missing.iter().take(5).map(String::as_str).collect();
    out.push(Finding {
        rule: Rule::TextLoss,
        detail: format!(
            "입력의 낱말 {}개가 출력에서 빠졌다: {}{}",
            missing.len(),
            shown.join(" · "),
            if missing.len() > 5 { " …" } else { "" }
        ),
    });
}

/// 태그를 공백으로 바꾼다. 화면에서 태그 자리는 글자가 아니라 경계다.
fn tags_as_space(text: &str) -> String {
    let ch: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < ch.len() {
        if ch[i] == '<' {
            if let Some((_, _, end)) = emphasis::parse_tag(&ch, i) {
                out.push(' ');
                i = end;
                continue;
            }
        }
        out.push(ch[i]);
        i += 1;
    }
    out
}

/// 줄 머리의 `1.` · `2)` 번호를 걷는다. **코드펜스 안은 그대로 둔다** — 거기 `1.` 은 목록
/// 번호가 아니라 내용이고, 걷으면 외부 구현이 코드 본문을 잃어도 못 잡는다.
fn strip_list_numbers(input: &str) -> String {
    let mut fenced = false;
    input
        .split_inclusive('\n')
        .map(|line| {
            let t = line.trim_start();
            if t.starts_with("```") {
                fenced = !fenced;
                return line;
            }
            if fenced {
                return line;
            }
            let digits = t.chars().take_while(char::is_ascii_digit).count();
            let rest = &t[digits..];
            if digits > 0 && (rest.starts_with(". ") || rest.starts_with(") ") || rest.starts_with(".\t")) {
                &rest[2..]
            } else {
                line
            }
        })
        .collect()
}

/// GitHub(과 옵시디언) 출력의 강조 태그를 마커로 읽는다.
///
/// 코어는 GFM 이 마커를 못 읽는 자리(`**설정(config)**을`)에서 `<strong>` 따위로 낸다.
/// 범위와 짝을 재는 쪽은 마크다운 마커로 읽으므로, 같은 뜻의 마커로 바꿔 놓고 잰다.
fn tags_as_markers(output: &str, channel: Channel) -> std::borrow::Cow<'_, str> {
    if !matches!(channel, Channel::GithubMarkdown | Channel::ObsidianMarkdown) || !output.contains('<') {
        return std::borrow::Cow::Borrowed(output);
    }
    let mut s = output.to_string();
    for (tag, marker) in [("strong", "**"), ("em", "*"), ("del", "~~")] {
        s = s.replace(&format!("<{tag}>"), marker).replace(&format!("</{tag}>"), marker);
    }
    std::borrow::Cow::Owned(s)
}

/// 노션 출력의 표 수. **한도 때문에 나눈 이어지는 표는 세지 않는다** — 코어는 긴 표를 머리글을 되풀이한
/// 표 여럿으로 내는데(바로 앞이 `</table>` 와 빈 줄이나 조각 경계), 그걸 따로 세면 다른 표가 글로 풀려
/// 사라진 것이 개수에 묻힌다.
fn notion_table_count(output: &str) -> usize {
    output
        .match_indices("<table header-row=")
        .filter(|&(at, _)| {
            let before = output[..at].trim_end_matches(['\n', PART_SEPARATOR]);
            !before.ends_with("</table>")
        })
        .count()
}

/// 역슬래시 이스케이프를 푼 글. `\*` 는 별표 한 글자다.
fn resolve_escapes(text: &str) -> std::borrow::Cow<'_, str> {
    if !text.contains('\\') {
        // 역슬래시가 없으면 통째로 복사할 이유가 없다. 훑기는 문서 수천 개를 돈다.
        return std::borrow::Cow::Borrowed(text);
    }
    let ch: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < ch.len() {
        if ch[i] == '\\' && ch.get(i + 1).is_some_and(|c| c.is_ascii_punctuation()) {
            out.push(ch[i + 1]);
            i += 2;
            continue;
        }
        out.push(ch[i]);
        i += 1;
    }
    std::borrow::Cow::Owned(out)
}

/// The text with its entity references decoded. A decoded `<Datum>` then looks like a tag and is dropped, on both
/// sides alike, because plain output has the bare characters: a word lost inside such brackets is not caught.
/// 엔티티 참조를 푼 글. 푼 `<Datum>` 은 태그처럼 보여 양쪽에서 똑같이 빠진다 — plain 출력에는 꺾쇠가 글자
/// 그대로 있어서다. 그런 꺾쇠 안에서만 낱말이 사라지면 잡지 못한다.
fn resolve_references(text: &str) -> std::borrow::Cow<'_, str> {
    if !text.contains('&') {
        return std::borrow::Cow::Borrowed(text);
    }
    let ch: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < ch.len() {
        let found = if ch[i] == '&' { emphasis::parse_reference(&ch, i) } else { None };
        match found {
            Some((c, end)) => {
                out.push(c);
                i = end;
            }
            None => {
                out.push(ch[i]);
                i += 1;
            }
        }
    }
    std::borrow::Cow::Owned(out)
}

/// `have` 에서 몫을 못 찾은 낱말. 순서는 보고용으로 지키되 같은 낱말을 여러 번 싣지 않는다.
fn missing_words(
    text: &str,
    read: Seam,
    have: &HashMap<String, usize>,
    seam: &HashSet<String>,
) -> Vec<String> {
    let mut have = have.clone();
    let mut missing = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for w in words(&bare(text, read)) {
        match have.get_mut(&w) {
            // 남은 몫이 있으면 하나 쓴다. 두 번 나온 말은 두 번 남아 있어야 한다.
            Some(n) if *n > 0 => *n -= 1,
            _ if seam.contains(&w) => {}
            _ => {
                if seen.insert(w.clone()) {
                    missing.push(w);
                }
            }
        }
    }
    missing
}

/// 조각 경계를 가로지르던 비교 단위.
///
/// **정상적인 분할을 손실로 세지 않기 위해서다.** 띄어쓰기 없는 일본어·중국어 문단이
/// 한도를 넘어 두 조각으로 나뉘면, 경계에 걸쳐 있던 조각이 양쪽으로 끊겨 어디에도 없게
/// 된다. 그렇다고 조각을 전부 이어 붙여서 세면 이번엔 원문에 없던 낱말이 생겨 진짜
/// 손실을 가려 준다 — 그래서 **이음매 주변만** 이어 붙여 따로 만든다.
fn seam_words(output: &str) -> HashSet<String> {
    // 비교 단위 하나가 걸치는 길이만 보면 된다. 긴 낱말까지 넉넉히 덮는 값.
    const EDGE: usize = 64;
    let mut out = HashSet::new();
    let parts: Vec<&str> = output.split(PART_SEPARATOR).collect();
    for pair in parts.windows(2) {
        let left: Vec<char> = pair[0].chars().collect();
        let tail: String = left[left.len().saturating_sub(EDGE)..].iter().collect();
        let head: String = pair[1].chars().take(EDGE).collect();
        out.extend(words(&bare(&strip_urls(&format!("{tail}{head}"), Seam::Glue), Seam::Glue)));
    }
    out
}

/// 마크업을 걷어낸 글자만 남긴다. **양쪽에 똑같이 적용해야 한다.**
///
/// 마커를 낱말 경계로 두면 `**금요일**에` 가 "금요일"+"에" 로 쪼개지는데 출력은
/// `금요일에` 한 낱말이라 사라진 것으로 잡힌다. 한국어는 조사가 붙어서 특히 그렇다.
/// 마커이거나 우리가 끼운 글자. 낱말을 셀 때는 없는 셈 친다.
fn is_marker(c: char) -> bool {
    matches!(c, '*' | '_' | '~' | '`' | '\u{200b}' | '\u{2060}')
}

fn bare(text: &str, seam: Seam) -> String {
    let ch: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    // 속성 값은 본문 흐름에 끼워 넣지 않고 뒤에 따로 모은다. 태그 자리에 무엇이든
    // 넣으면 `<b>굵게</b>이다` 가 두 낱말로 쪼개진다 — 입력은 `굵게이다` 한 낱말이다.
    let mut attrs = String::new();
    let mut i = 0;
    while i < ch.len() {
        if ch[i] == '<' {
            // **주석은 내용이 아니다.** `<!-- … -->` 안의 낱말은 화면에 안 보이는
            // 것이 맞으니, 지운 출력을 손실로 세지 않는다.
            if ch[i..].starts_with(&['<', '!', '-', '-']) {
                if let Some(len) = ch[i + 4..].windows(3).position(|w| w == ['-', '-', '>']) {
                    i += 4 + len + 3;
                    continue;
                }
            }
            if let Some((tag, _, end)) = emphasis::parse_tag(&ch, i) {
                if BLOCK_TAGS.contains(&tag.as_str()) {
                    out.push(' ');
                }
                // 태그는 지우되 **속성 값은 남긴다.** `<a href="…">` 의 주소는 화면에
                // 안 보여도 실제로 배달되는 내용이다. 지우면 링크가 사라진 것으로 잡힌다.
                // **내용을 실은 속성만 남긴다** — `href`·`src`·`alt`·`title`. `align="center"`
                // 나 `style="…"` 은 화면에 글자로 안 보이니, 태그를 벗긴 출력에서 그
                // 값이 빠졌다고 손실로 세면 안 된다. `alt` 는 **그것을 그리는 태그에서만** 내용이다
                // — `<div … alt="stainless">` 의 `alt` 는 브라우저도 GitHub 도 안 보인다(실제 README
                // 에서 나왔다). 그 `div` 를 벗긴 출력을 손실로 세면 안 된다.
                let alt_shown = matches!(tag.as_str(), "img" | "area" | "input");
                let mut quoted = false;
                let mut keep = false;
                let mut name = String::new();
                for &c in &ch[i..end] {
                    if c == '"' {
                        quoted = !quoted;
                        if quoted {
                            keep = match name.trim_end_matches('=') {
                                "href" | "src" | "title" => true,
                                "alt" => alt_shown,
                                _ => false,
                            };
                        } else {
                            attrs.push(' ');
                            name.clear();
                        }
                    } else if quoted {
                        // 속성 값도 본문과 **같은 잣대로** 씻는다. 여기만 `_` 를 남기면
                        // 입력의 `csrf_token` 이 출력에서는 `csrftoken` 이 되어, 멀쩡한
                        // 낱말이 사라진 것으로 잡힌다.
                        if keep && !is_marker(c) {
                            attrs.push(c);
                        }
                    } else if c.is_ascii_alphabetic() || c == '=' {
                        name.push(c.to_ascii_lowercase());
                    } else {
                        name.clear();
                    }
                }
                i = end;
                if seam == Seam::Split {
                    out.push(' ');
                }
                continue;
            }
        }
        // 폭 없는 공백도 지운다 — 우리가 일부러 끼운 것이라 낱말을 쪼개면 안 된다.
        if !is_marker(ch[i]) {
            out.push(ch[i]);
        } else if ch[i] == '`' && seam == Seam::Split {
            // 코드 스팬의 울타리는 띄어 읽을 때 경계다. 렌더러가 스팬 가장자리의 공백을
            // 벗기므로(CommonMark) `x\` 등)로` 가 출력에서는 `x\`등)로` 인데, 화면에서는
            // 코드 상자로 갈려 보인다 — 붙여 읽으면 없던 손실이 잡힌다.
            out.push(' ');
        }
        i += 1;
    }
    if !attrs.is_empty() {
        out.push(' ');
        out.push_str(&attrs);
    }
    out
}

/// 글자 사이를 띄지 않는 문자인가 — 한자·가나.
///
/// **한글은 뺀다.** 어절 단위로 띄어 써서 낱말 비교가 그대로 통한다. 같은 "CJK" 라도
/// 여기서는 갈린다. 코어의 `is_cjk` 와 목적이 다른 판정이라 여기 따로 둔다 —
/// 채점기는 코어와 독립이어야 한다.
fn runs_together(c: char) -> bool {
    let cp = c as u32;
    (0x3040..=0x30FF).contains(&cp)      // 히라가나 · 가타카나
        || (0x3400..=0x4DBF).contains(&cp)   // 한자 확장 A
        || (0x4E00..=0x9FFF).contains(&cp)   // 한중일 통합 한자
        || (0xF900..=0xFAFF).contains(&cp)   // 호환 한자
        || (0xFF66..=0xFF9F).contains(&cp)   // 반각 가타카나
        || (0x20000..=0x3FFFD).contains(&cp) // 한자 확장 B 이상
}

/// 그림문자. 이모지는 영숫자가 아니라서 낱말 쪼개기로는 아예 안 잡힌다.
fn is_pictograph(c: char) -> bool {
    let cp = c as u32;
    (0x1F000..=0x1FAFF).contains(&cp)
        || (0x2600..=0x27BF).contains(&cp)
        || (0x2B00..=0x2BFF).contains(&cp)
}

/// 비교 단위. 라틴은 낱말, **CJK 는 두 글자 조각**이다.
///
/// 일본어·중국어는 띄어쓰기가 없어서 한 문장이 통째로 한 낱말이 된다. 그러면 한 글자만
/// 달라져도 그 문장 전체가 사라진 것으로 잡힌다. 한국어는 어절 단위로 띄어 써서
/// 이 문제가 없다 — 같은 "CJK" 라도 여기서는 갈린다.
///
/// **한 글자짜리와 이모지도 센다.** 이 규칙이 약속하는 것은 "대충 다 옮겼다"가 아니라
/// **저자가 쓴 것이 남아 있다**는 쪽이다. 등급·선택지·버전 번호는 한 글자로 서고,
/// 이모지만 있는 줄도 저자가 쓴 내용이다. 실제 문서 2289건으로 재보면 한 글자와
/// 이모지를 세는 값은 신규 findings 1건 — 느슨하게 둘 이유가 없다.
fn words(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for c in text.chars().filter(|&c| is_pictograph(c)) {
        out.push(c.to_string());
    }
    for token in text.split(|c: char| !c.is_alphanumeric()) {
        let chars: Vec<char> = token.chars().collect();
        if chars.is_empty() {
            continue;
        }
        if chars.len() >= 2 && chars.iter().any(|&c| runs_together(c)) {
            // 두 글자씩 겹쳐 가며 자른다. 내용이 실제로 빠지면 조각도 빠진다.
            for w in chars.windows(2) {
                out.push(w.iter().collect());
            }
        } else {
            out.push(token.to_string());
        }
    }
    out
}

/// 셈에서 뺄 것을 뺀 입력. **본문만 남긴다.**
///
/// 코드펜스의 info 문자열을 뺀다 — ` ```rust ` 의 "rust" 는 표시지 본문이 아니다.
/// 입력에만 적용한다. 출력에서 펜스 줄을 지우면 없던 손실이 생긴다.
fn prose_only(input: &str, seam: Seam) -> String {
    let no_fence_info: String = input
        .lines()
        .map(|l| {
            let t = l.trim_start();
            if t.starts_with("```") || t.starts_with("~~~") {
                ""
            } else {
                l
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    strip_urls(&no_fence_info, seam)
}

/// 걷어낸 자리를 어떻게 읽을 것인가.
///
/// 주소뿐 아니라 **태그를 지운 자리도 같다.** `<b>굵게</b>이다` 는 붙여 읽어야
/// `굵게이다` 한 낱말이 되고, 코드 안의 `SQLite<br/>메타데이터` 는 띄어 읽어야
/// 출력(`SQLite&lt;br/&gt;메타데이터`)과 낱말이 맞는다. 어느 쪽인지는 그 자리만
/// 봐서는 모른다.
#[derive(Clone, Copy, PartialEq)]
enum Seam {
    /// 양옆을 붙여 읽는다. `[안전 시트](주소)의` → `안전 시트의`
    Glue,
    /// 자리에 경계를 남긴다. `[안전 시트](주소)의` → `안전 시트 의`
    Split,
}

/// **URL 과 앵커를 뺀 글.** 입력과 출력 양쪽에 똑같이 쓴다.
///
/// 주소 안쪽은 저자가 쓴 글이 아니라 기계 부품이고, 채널마다 href 로 가든 괄호로 가든
/// 조각이 달라진다. **한쪽에서만 빼면 낱말 경계가 어긋난다** — `[안전 시트](주소)의` 는
/// 입력에서 `[안전 시트]의` 가 되어 "시트의" 한 낱말인데, 주소를 그대로 둔 출력에서는
/// "시트" 와 "의" 로 갈린다.
fn strip_urls(text: &str, seam: Seam) -> String {
    let ch: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(ch.len());
    let mut i = 0;
    while i < ch.len() {
        // `](주소)` 의 괄호 안
        if ch[i] == ']' && ch.get(i + 1) == Some(&'(') {
            if let Some(end) = emphasis::link_end(&ch, i) {
                i = end;
                if seam == Seam::Split {
                    out.push(' ');
                }
                continue;
            }
        }
        // 링크 라벨의 대괄호. **경계인지 아닌지가 채널마다 갈린다** — 입력의
        // `See[패널` 은 대괄호가 지워진 출력에서 `See패널` 한 낱말이 된다. 지우는 쪽으로
        // 맞추고, 경계가 남는 읽기는 `Seam::Split` 이 맡는다.
        if ch[i] == '[' || ch[i] == ']' {
            i += 1;
            if seam == Seam::Split {
                out.push(' ');
            }
            continue;
        }
        // `<url>` · `<url|텍스트>` — 오토링크와 슬랙 레거시 링크. 주소는 빼고 텍스트만
        // 남긴다. 텍스트가 주소 그대로면 아무것도 안 남긴다 — 출력은 `<url>` 이나
        // `<a href>` 로 나가서 어차피 주소만 있고, 남기면 입력에만 낱말이 생긴다.
        if ch[i] == '<'
            && (ch[i + 1..].starts_with(&['h', 't', 't', 'p', ':', '/', '/'])
                || ch[i + 1..].starts_with(&['h', 't', 't', 'p', 's', ':', '/', '/']))
        {
            if let Some(close) = ch[i + 1..].iter().position(|&c| c == '>') {
                let body = &ch[i + 1..i + 1 + close];
                let (url, label) = match body.iter().position(|&c| c == '|') {
                    Some(bar) => (&body[..bar], Some(&body[bar + 1..])),
                    None => (body, None),
                };
                // 공백은 텍스트에는 와도 주소에는 못 온다.
                if !url.iter().any(|c| c.is_whitespace()) {
                    if let Some(label) = label {
                        if label != url {
                            out.extend(label.iter());
                        }
                    }
                    i += 1 + close + 1;
                    if seam == Seam::Split {
                        out.push(' ');
                    }
                    continue;
                }
            }
        }
        // 맨몸 URL 과 앵커.
        //
        // **스킴까지 봐야 한다.** `http` 로 시작하기만 하면 먹어 치우면 `http2` 같은
        // 낱말이 통째로 사라져서, 정작 내용이 빠졌을 때 못 잡는다(거짓 음성).
        let scheme = ch[i..].starts_with(&['h', 't', 't', 'p', ':', '/', '/'])
            || ch[i..].starts_with(&['h', 't', 't', 'p', 's', ':', '/', '/']);
        // 앵커는 **링크 목적지 자리에서만** 뺀다. `(#` 만 보면 출력의 `(#1391 …)`
        // 같은 평범한 괄호까지 먹어서, 입력에만 남은 낱말이 생긴다.
        let anchor = ch[i] == '#' && i > 1 && ch[i - 1] == '(' && ch[i - 2] == ']';
        if scheme || anchor {
            // **주소에 올 수 없는 글자에서 멈춘다.** 한 글자라도 더 먹으면 입력에서만
            // 태그가 깨져서, 속성 이름이 본문 낱말로 둔갑한다 — `<form action="…"
            // method="POST">` 에서 닫는 따옴표까지 먹으면 입력 쪽만 `method` 를 낱말로
            // 센다.
            //
            // **멈출 글자는 `bare` 가 남기는 것 중에서만 고른다.** 백틱처럼 `bare` 가
            // 지우는 글자에서 멈추면 반대쪽으로 어긋난다 — 입력의 `` `주소`이고 `` 는
            // `이고` 로 남는데 출력은 `주소이고` 한 낱말이라, 없던 손실이 생긴다.
            // **ASCII 밖에서도 멈춘다.** 주소에 한글이 날것으로 들어갈 수 없으니
            // `…usb.zip에서` 의 `에서` 는 주소가 아니라 글이다. 안 멈추면 출력에서만
            // 조사가 주소에 먹혀 없던 손실이 생긴다.
            while i < ch.len()
                && !ch[i].is_whitespace()
                && ch[i].is_ascii()
                && !"()<>\"".contains(ch[i])
            {
                // 이스케이프된 형태에서도 같은 자리에서 멈춘다. 텔레그램 HTML 은 `<` 를
                // `&lt;` 로 내보내므로, 엔티티를 안 보면 출력에서만 주소가 더 길어져
                // 뒤에 붙은 글자를 먹어 버린다.
                if emphasis::parse_entity(&ch, i).is_some() {
                    break;
                }
                i += 1;
            }
            if seam == Seam::Split {
                out.push(' ');
            }
            continue;
        }
        out.push(ch[i]);
        i += 1;
    }
    out
}

/// 조각 하나하나가 한도 안인가. 분할이 있는 이유 자체다.
fn over_limit(output: &str, channel: Channel, out: &mut Vec<Finding>) {
    for (i, part) in output.split(PART_SEPARATOR).enumerate() {
        let n = part.chars().count();
        if n > channel.limit() {
            out.push(Finding {
                rule: Rule::OverLimit,
                detail: format!("{}번 조각이 {}자 — 한도 {}자", i + 1, n, channel.limit()),
            });
        }
    }
}

/// **핵심 규칙.** 입력에서 강조였던 구간이 출력에서도 같은 구간으로 있는가.
///
/// 입력 쪽 기준은 `emphasis` 의 참조 짝짓기다. 코어와 따로 쓴 구현이라,
/// 둘이 같은 답을 내는 것 자체가 검증이 된다.
/// 조각 경계에서 갈라진 마크업을 도로 잇는다.
///
/// **정상적인 분할을 "범위가 좁다"로 세지 않기 위해서다.** 한도를 넘겨 나눌 때 열린
/// 태그는 조각 끝에서 닫고 다음 조각 앞머리에서 다시 연다. 그대로 읽으면 범위 하나가
/// 둘로 보인다 — `reverseForm(options?: ReverseFormOptions): string` 이 둘로 잘린 것이
/// 실제로 그렇게 잡히고 있었다.
///
/// 이어 붙인 자리에는 아무것도 넣지 않는다. 끊긴 자리가 곧 원문에서 이어지던 자리다.
/// `spaced` 면 태그 이음매에도 공백을 둔다 — 텔레그램 HTML 로 바꿔 잰 `mrkdwn` 은 마커로 닫고 열어서,
/// 마크다운 채널처럼 이음매의 공백이 털려 있다.
fn rejoin_parts(output: &str, spaced: bool) -> String {
    let mut out = String::with_capacity(output.len());
    for (i, part) in output.split(PART_SEPARATOR).enumerate() {
        if i == 0 {
            out.push_str(part);
            continue;
        }
        let mut rest = part;
        let mut stitched = false;
        // 조각이 여러 겹으로 다시 열렸으면 그만큼 벗긴다.
        while let Some((name, end)) = opening_tag(rest) {
            // HTML 태그 이름은 대소문자를 가리지 않는다. `parse_tag` 가 소문자로
            // 맞춰 주므로 견주는 쪽도 맞춰야 한다 — 다른 구현이 `</CODE>` 를 내면
            // 여기서 못 알아보고 다시 거짓 경보가 난다.
            let close = format!("</{name}>");
            // 바이트로 끊어 보는 자리라 글자 경계를 먼저 확인한다 — 한글 한 글자가
            // 세 바이트라, 안 보고 자르면 그 자리에서 죽는다.
            let Some(at) = out.len().checked_sub(close.len()) else { break };
            if !out.is_char_boundary(at) || !out[at..].eq_ignore_ascii_case(&close) {
                break;
            }
            out.truncate(at);
            rest = &rest[end..];
            stitched = true;
        }
        // 마크다운 채널은 마커로 닫고 다시 연다 — 조각 끝과 다음 조각 앞머리에 같은
        // 마커가 마주 보면 그 자리가 이음매다. 안쪽부터 여러 겹일 수 있다.
        let mut marker_seam = false;
        while let Some(m) =
            ["``", "`", "**", "~~", "*"].into_iter().find(|m| rest.starts_with(m) && out.ends_with(m))
        {
            out.truncate(out.len() - m.len());
            rest = &rest[m.len()..];
            stitched = true;
            marker_seam = true;
        }
        if !stitched {
            out.push('\n');
        } else if marker_seam || spaced {
            // 마커 이음매에는 공백을 하나 둔다. 코어가 닫는 마커 앞과 여는 마커 뒤의
            // 공백을 털어 내므로(공백 옆 마커는 마커가 아니다), 그냥 붙이면 `말` 과
            // `이어서` 가 한 낱말이 된다.
            out.push(' ');
        }
        out.push_str(rest);
    }
    out
}

/// 글 맨 앞이 여는 태그면 그 이름과 끝 자리(`>` 다음)를 준다.
fn opening_tag(s: &str) -> Option<(String, usize)> {
    // **태그 하나만큼만 읽는다.** 조각 전체를 글자 벡터로 만들면 경계마다 조각 크기의
    // 할당이 든다.
    if !s.starts_with('<') {
        return None;
    }
    let close = s.find('>')?;
    let ch: Vec<char> = s[..=close].chars().collect();
    let (name, closing, _) = emphasis::parse_tag(&ch, 0)?;
    if closing || name.is_empty() {
        return None;
    }
    Some((name, close + 1))
}

fn emphasis_range(input: &str, output: &str, channel: Channel, per_line: bool, out: &mut Vec<Finding>) {
    if channel == Channel::Plain {
        // 마크업을 지우는 채널이라 잴 것이 없다. 여기서 억지로 재면 규칙이 거짓말을 한다.
        return;
    }
    let wanted = emphasis::scan_markdown(input, Mode::Repair);
    let mut want = wanted.spans;
    // **노션은 강조를 줄마다 닫는다** — 코어가 `**줄을\n넘는**` 을 `**줄을**\n**넘는**` 으로 낸다. 출력을
    // 이어 붙여 재면 원래 줄마다 따로 쓴 `**a**\n**b**` 까지 하나로 붙어 거짓 실패가 나고, 한 범위로
    // 보면 줄 사이가 어긋나도 통과한다. 원문 범위를 줄에서 나눠 줄마다 잰다.
    if per_line {
        want = want
            .into_iter()
            .zip(wanted.raw)
            .flat_map(|(w, raw)| {
                raw.split('\n')
                    .map(emphasis::normalize_ws)
                    .filter(|t| !t.is_empty())
                    .map(|text| Span { kind: w.kind, text })
                    .collect::<Vec<_>>()
            })
            .collect();
    }
    if want.is_empty() {
        return;
    }
    let scan = |text: &str| match channel {
        Channel::TelegramHtml | Channel::Html => emphasis::scan_html(text).spans,
        _ => emphasis::scan_markdown(text, output_mode(channel)).spans,
    };
    let plain = output.replace(PART_SEPARATOR, "\n");
    let mut got = scan(&plain);
    // **조각 경계에서 갈라진 범위도 후보로 넣는다.** 한도를 넘겨 나눌 때 열린 태그는
    // 조각 끝에서 닫고 다음 조각에서 다시 열리므로, 범위 하나가 둘로 보인다. 이어 붙인
    // 쪽을 *더해* 둔다 — 바꿔치기하면 경계에서 우연히 이웃한 두 범위가 하나로 붙어,
    // 이번에는 멀쩡한 범위가 "넓다"로 잡힌다.
    //
    // **이어 붙여서 새로 생긴 것만 더한다.** 그대로인 범위까지 한 번 더 넣으면 같은
    // 범위 하나가 원문의 두 자리를 채워서, 정작 강조를 잃은 쪽이 통과한다.
    if channel != Channel::Plain && output.contains(PART_SEPARATOR) {
        let mut before: HashMap<(emphasis::Kind, String), usize> = HashMap::new();
        for g in &got {
            *before.entry((g.kind, g.text.clone())).or_default() += 1;
        }
        for g in scan(&rejoin_parts(output, per_line && channel == Channel::TelegramHtml)) {
            match before.get_mut(&(g.kind, g.text.clone())) {
                Some(n) if *n > 0 => *n -= 1,
                _ => got.push(g),
            }
        }
    }

    let mut pool: Vec<&Span> = got.iter().collect();
    for w in &want {
        match pool.iter().position(|g| g.kind == w.kind && g.text == w.text) {
            Some(at) => {
                pool.remove(at);
            }
            None => {
                // **어느 쪽으로 어긋났는지**가 진단의 전부다. 비슷한 것을 보여 주는 것으로는
                // 출력이 더 넓게 잡았는지 좁게 잡았는지 알 수 없고, 그 둘은 원인이 다르다.
                let wider = pool.iter().find(|g| g.kind == w.kind && g.text.contains(&w.text));
                let narrower = pool.iter().find(|g| g.kind == w.kind && w.text.contains(&g.text));
                let detail = match (wider, narrower) {
                    (Some(g), _) => format!(
                        "{} 범위가 원문보다 넓다\n      원문: {}\n      출력: {}",
                        w.kind.label(),
                        w.text,
                        g.text
                    ),
                    (None, Some(g)) => format!(
                        "{} 범위가 원문보다 좁다\n      원문: {}\n      출력: {}",
                        w.kind.label(),
                        w.text,
                        g.text
                    ),
                    (None, None) => {
                        format!("{} 범위가 출력에 아예 없다: {}", w.kind.label(), w.text)
                    }
                };
                out.push(Finding { rule: Rule::EmphasisRange, detail });
            }
        }
    }
}

/// 출력을 훑는 짝짓기 모드. 슬랙은 출력을 CommonMark 로 다시 읽어서, 닫기 판정까지 그 규칙으로 잰다
/// (실측 2026-10-01). GitHub 은 그 자리를 태그로 내므로 엄격 모드면 된다.
fn output_mode(channel: Channel) -> Mode {
    if channel == Channel::SlackMarkdown { Mode::CommonMark } else { Mode::Strict }
}

/// 변환되지 않은 마커가 남았는가.
///
/// **`**` 가 출력에 남으면 그건 실패다.** 정상이라면 전부 태그나 채널 문법으로 바뀌었어야
/// 한다. 원본 고장이 몇 달을 간 이유가 정확히 "틀려도 채널이 200 을 준다"였고,
/// 그래서 이 불변식을 테스트에 박아 둔다.
fn stray_markers(input: &str, output: &str, channel: Channel, out: &mut Vec<Finding>) {
    match channel {
        Channel::SlackMarkdown | Channel::GithubMarkdown | Channel::NotionMarkdown | Channel::ObsidianMarkdown => {
            // 마크다운을 그대로 내보내는 채널이라 마커가 남는 것이 정상이다.
            // 대신 **짝이 맞아야** 한다 — **조각마다.** 조각은 각각 메시지 하나라, 이어
            // 붙여 놓고 보면 경계에서 갈린 스팬이 멀쩡해 보인다.
            let mut scan = emphasis::Scan::default();
            for part in output.split(PART_SEPARATOR) {
                scan.unpaired.extend(emphasis::scan_markdown(part, output_mode(channel)).unpaired);
            }
            // **저자가 남긴 짝 없는 마커는 우리 잘못이 아니다.** 입력에 이미 짝 없이
            // 서 있던 것을 그대로 내보내는 것은 충실한 전달이지 결함이 아니다. 종류별로
            // 입력에 있던 만큼을 빼고, 출력에서 늘어난 것만 신고한다.
            let mut budget: HashMap<String, usize> = HashMap::new();
            for u in emphasis::scan_markdown(input, Mode::Strict).unpaired {
                *budget.entry(u.marker).or_default() += 1;
            }
            for u in scan.unpaired {
                if let Some(n) = budget.get_mut(&u.marker) {
                    if *n > 0 {
                        *n -= 1;
                        continue;
                    }
                }
                out.push(Finding {
                    rule: Rule::StrayMarker,
                    detail: format!("짝 없는 `{}` — …{}…", u.marker, u.context),
                });
            }
        }
        _ => {
            let text = strip_verbatim(&output.replace(PART_SEPARATOR, "\n"), channel, input);
            // 브라우저 채널은 블록도 태그라 `<p>** 배포` 처럼 태그가 마커에 붙는다. 화면에서
            // 태그 자리는 경계이니 공백으로 읽는다 — 안 그러면 글자로 둔 마커를 여는 마커로 본다.
            let text = if channel == Channel::Html { tags_as_space(&text) } else { text };
            // **저자가 `\*` 로 이스케이프해 둔 마커는 글자다.** 코어가 이스케이프를 풀어 내보내므로
            // 출력에는 맨몸 `*` 로 남는데, 그건 우리가 변환 못 한 마커가 아니다.
            // 입력에 이스케이프된 만큼을 예산으로 두고 그만큼은 넘어간다.
            // **런 길이까지 맞춰 센다.** 글자별 총량으로 두면 따로 떨어진 `\*` 두 개가
            // 엉뚱한 자리의 `**` 하나를 면제해 준다.
            let mut escaped: HashMap<(char, usize), usize> = HashMap::new();
            let ich: Vec<char> = input.chars().collect();
            let mut k = 0;
            while k < ich.len() {
                if ich[k] != '\\' {
                    k += 1;
                    continue;
                }
                let Some(&marker) = ich.get(k + 1) else { break };
                if !matches!(marker, '*' | '_' | '~') {
                    k += 2;
                    continue;
                }
                // `\*\*\*` 처럼 이어진 것은 한 런이다.
                let mut n = 0;
                while ich.get(k) == Some(&'\\') && ich.get(k + 1) == Some(&marker) {
                    n += 1;
                    k += 2;
                }
                *escaped.entry((marker, n)).or_default() += 1;
            }
            // 참조 모델도 글자로 읽은 마커는 글자 수만큼 넘어간다(마스킹 번호 `4***-****`).
            let mut literal = emphasis::scan_markdown(input, Mode::Repair).literal;
            let ch: Vec<char> = text.chars().collect();
            let mut i = 0;
            while i < ch.len() {
                let c = ch[i];
                if !matches!(c, '*' | '_' | '~') {
                    i += 1;
                    continue;
                }
                let run = emphasis::run_len(&ch, i, c);
                if run >= 2 {
                    let prev = if i > 0 { Some(ch[i - 1]) } else { None };
                    let next = ch.get(i + run).copied();
                    // 식별자 안의 밑줄은 강조가 아니다 — `GUID-1234__GUID-5678` 처럼
                    // 글자 사이에 낀 `__` 는 파서도 글자로 둔다. 같은 예외를 여기도 둔다.
                    if c == '_'
                        && prev.is_some_and(char::is_alphanumeric)
                        && next.is_some_and(char::is_alphanumeric)
                    {
                        i += run;
                        continue;
                    }
                    // 강조가 될 수 있었던 자리인가 — 열 수 있거나, 앞이 공백이 아니어서
                    // 닫는 자리일 수 있거나. `2 ** 3` 처럼 양쪽이 공백인 것은 글자다.
                    let could_be_emphasis = emphasis::can_open(prev, next)
                        || !prev.is_none_or(char::is_whitespace);
                    if could_be_emphasis {
                        if let Some(n) = escaped.get_mut(&(c, run)) {
                            if *n > 0 {
                                *n -= 1;
                                i += run;
                                continue;
                            }
                        }
                        if let Some(n) = literal.get_mut(&c) {
                            if *n >= run {
                                *n -= run;
                                i += run;
                                continue;
                            }
                        }
                        let from = i.saturating_sub(10);
                        let to = (i + run + 10).min(ch.len());
                        out.push(Finding {
                            rule: Rule::StrayMarker,
                            detail: format!(
                                "변환되지 않은 `{}` — …{}…",
                                ch[i..i + run].iter().collect::<String>(),
                                ch[from..to].iter().collect::<String>().replace('\n', "⏎")
                            ),
                        });
                    }
                }
                i += run;
            }
        }
    }
}

/// 코드·고정폭 구간을 들어낸다. 그 안의 `*` 는 글자이지 마커가 아니다.
///
/// Plain 채널은 코드 표시가 출력에 안 남으므로(마크업을 지우는 것이 일이다)
/// **입력에서 코드였던 덩어리를 찾아 지운다.** `wiki/**/*.md` 같은 glob 이
/// 코드 스팬 안에 들어 있는 문서가 실제로 있다.
fn strip_verbatim(text: &str, channel: Channel, input: &str) -> String {
    if channel == Channel::Plain {
        let mut out = text.to_string();
        for chunk in verbatim_chunks(input) {
            if chunk.contains('*') || chunk.contains('_') || chunk.contains('~') {
                out = out.replace(&chunk, " ");
            }
        }
        return out;
    }
    if !matches!(channel, Channel::TelegramHtml | Channel::Html) {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    // **먼저 나오는 쪽을 집는다.** `<pre` 를 우선하면 그 앞에 있던 `<code>` 구간이
    // 통째로 살아남는다 — 그 안의 `packages/**` 같은 글로브가 남은 마커로 신고된다.
    while let Some(start) = [rest.find("<pre"), rest.find("<code")].into_iter().flatten().min() {
        out.push_str(&rest[..start]);
        let tail = &rest[start..];
        let close = if tail.starts_with("<pre") { "</pre>" } else { "</code>" };
        match tail.find(close) {
            Some(end) => rest = &tail[end + close.len()..],
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

/// 입력에서 코드였던 덩어리들. 코드펜스 본문과 인라인 코드 스팬.
fn verbatim_chunks(input: &str) -> Vec<String> {
    let mut chunks = Vec::new();
    let mut fence = false;
    for line in input.lines() {
        let t = line.trim_start();
        if t.starts_with("```") || t.starts_with("~~~") {
            fence = !fence;
            continue;
        }
        if fence {
            chunks.push(line.to_string());
            continue;
        }
        let mut rest = line;
        while let Some(start) = rest.find('`') {
            let after = &rest[start + 1..];
            match after.find('`') {
                Some(end) => {
                    chunks.push(after[..end].to_string());
                    rest = &after[end + 1..];
                }
                None => break,
            }
        }
    }
    chunks
}

/// 연 태그를 닫았는가, 채널이 받는 태그만 썼는가, 글자로서의 `<`·`&` 를 이스케이프했는가.
fn html_tags(output: &str, allowed: &[&str], ignore_wrappers: bool, out: &mut Vec<Finding>) {
    let ch: Vec<char> = output.chars().collect();
    let mut stack: Vec<String> = Vec::new();
    let mut i = 0;
    while i < ch.len() {
        match ch[i] {
            '<' => match emphasis::parse_tag(&ch, i) {
                Some((name, closing, end)) => {
                    if !allowed.contains(&name.as_str()) && !(ignore_wrappers && wrappers::allows(&name, &stack)) {
                        out.push(Finding {
                            rule: Rule::DisallowedTag,
                            detail: format!("채널이 받지 않는 태그: <{name}>"),
                        });
                    }
                    // **이벤트 속성은 어떤 태그에 붙어도 안 된다.** 출력이 `innerHTML` 로
                    // 들어가는 채널에서 원문의 `onclick=` 이 새면 스크립트가 돈다.
                    let tag: String = ch[i..end].iter().collect::<String>().to_ascii_lowercase();
                    let attrs = attr_names(&tag);
                    // 브라우저 채널만 — 링크 주소가 `innerHTML` 에서 눌리는 곳이다.
                    let browser = allowed.contains(&"table");
                    // **속성값 자체를 본다.** 태그 전체에서 안전한 접두사를 찾으면 다른 속성에 끼운
                    // `title='href="https://"'` 가 위험한 `href` 를 통과시킨다. 앞 공백은 코어처럼 턴다.
                    // 이미지 `src` 도 같다 — 불러오는 주소다. 호출자가 스킴 목록을 넓혔으면 그 채점은
                    // 이 기본 목록보다 엄격하게 잡힌다(코어 출력만 잴 때는 기본값이다).
                    let unsafe_href = browser
                        && ["href", "src"].iter().filter_map(|a| attr_value(&tag, a)).any(|v| {
                            let v = v.trim_start();
                            !["http://", "https://", "mailto:"].iter().any(|p| v.starts_with(p))
                        });
                    if unsafe_href {
                        out.push(Finding { rule: Rule::DisallowedTag, detail: format!("안전하지 않은 링크 주소: {tag}") });
                    }
                    if attrs.iter().any(|a| a.starts_with("on")) {
                        out.push(Finding {
                            rule: Rule::DisallowedTag,
                            detail: format!("이벤트 속성이 샌 태그: {tag}"),
                        });
                    }
                    if closing {
                        match stack.iter().rposition(|n| *n == name) {
                            Some(at) => {
                                for n in stack.drain(at..).skip(1) {
                                    out.push(Finding {
                                        rule: Rule::UnclosedTag,
                                        detail: format!("<{n}> 이 </{name}> 안에서 닫히지 않았다"),
                                    });
                                }
                            }
                            None => out.push(Finding {
                                rule: Rule::UnclosedTag,
                                detail: format!("열린 적 없는 </{name}>"),
                            }),
                        }
                    } else if !VOID_TAGS.contains(&name.as_str())
                        // In an icon `/>` closes the tag.
                        // 아이콘에서는 `/>` 가 태그를 닫는다.
                        && !(ignore_wrappers && tag.ends_with("/>") && wrappers::in_icon(&name, &stack))
                    {
                        stack.push(name);
                    }
                    i = end;
                }
                None => {
                    out.push(Finding {
                        rule: Rule::RawHtmlChar,
                        detail: format!("이스케이프되지 않은 `<` — …{}…", context(&ch, i)),
                    });
                    i += 1;
                }
            },
            '&' => {
                if let Some((_, end)) = emphasis::parse_entity(&ch, i) {
                    i = end;
                } else {
                    out.push(Finding {
                        rule: Rule::RawHtmlChar,
                        detail: format!("이스케이프되지 않은 `&` — …{}…", context(&ch, i)),
                    });
                    i += 1;
                }
            }
            _ => i += 1,
        }
    }
    for n in stack {
        out.push(Finding { rule: Rule::UnclosedTag, detail: format!("<{n}> 이 끝까지 안 닫혔다") });
    }
}

/// 태그에서 속성 하나의 값을 읽는다. 따옴표 안의 같은 글자에 속지 않도록 이름·값 순서대로 훑는다.
pub(crate) fn attr_value(tag: &str, want: &str) -> Option<String> {
    let body = tag.trim_start_matches('<').trim_start_matches('/');
    let mut rest = &body[body.find(|c: char| c.is_whitespace() || c == '/' || c == '>').unwrap_or(body.len())..];
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '/');
        let name_len = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '-')).unwrap_or(rest.len());
        if name_len == 0 {
            return None;
        }
        let name = &rest[..name_len];
        rest = rest[name_len..].trim_start();
        let value = if let Some(after) = rest.strip_prefix('=') {
            let after = after.trim_start();
            match after.chars().next() {
                Some(q @ ('"' | '\'')) => {
                    let end = after[1..].find(q).map_or(after.len(), |e| e + 1);
                    rest = after.get(end + 1..).unwrap_or("");
                    after[1..end].to_string()
                }
                _ => {
                    let end = after.find(|c: char| c.is_whitespace() || c == '>').unwrap_or(after.len());
                    rest = &after[end..];
                    after[..end].to_string()
                }
            }
        } else {
            String::new()
        };
        if name == want {
            return Some(value);
        }
    }
}

/// 태그의 속성 이름들. **따옴표 안은 값이라 보지 않는다** — 값 안에 이스케이프된 글자로 든
/// `onclick=` 은 속성이 아니다. 이름은 공백이나 `/` 뒤에 온다(`<sub/onclick=…>`).
fn attr_names(tag: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut quote: Option<char> = None;
    let mut cur = String::new();
    // 태그 이름을 건너뛴다.
    let body = tag.trim_start_matches('<').trim_start_matches('/');
    let body = &body[body.find(|c: char| c.is_whitespace() || c == '/' || c == '>').unwrap_or(body.len())..];
    for c in body.chars() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == '"' || c == '\'' => quote = Some(c),
            None if c.is_ascii_alphanumeric() || c == '-' => cur.push(c),
            None => {
                if !cur.is_empty() {
                    names.push(std::mem::take(&mut cur));
                }
            }
        }
    }
    if !cur.is_empty() {
        names.push(cur);
    }
    names
}

fn context(ch: &[char], at: usize) -> String {
    let from = at.saturating_sub(10);
    let to = (at + 12).min(ch.len());
    ch[from..to].iter().collect::<String>().replace('\n', "⏎")
}

/// 고정폭 표의 열이 **표시 폭** 기준으로 맞는가.
///
/// 문자 수로 맞춘 구현은 한글이 든 표에서 반드시 어긋난다. 이 규칙이 그것을 잡는다.
fn tables(input: &str, output: &str, channel: Channel, out: &mut Vec<Finding>) {
    // **표를 직접 그리는 채널은 폭을 재지 않는다.** 슬랙 `markdown_text` 와 GitHub 은 GFM 표를
    // 그대로 받으므로 열이 글자로 맞아 있을 이유가 없다. 대신 **표가 표로 남았는가**를
    // 본다 — 고정폭으로 내려갔거나 산문으로 풀렸으면 화면에서 표가 사라진 것이다.
    if matches!(
        channel,
        Channel::SlackMarkdown
            | Channel::GithubMarkdown
            | Channel::NotionMarkdown
            | Channel::ObsidianMarkdown
            | Channel::Html
    ) {
        let want = gfm_table_count(input);
        let got = if channel == Channel::Html {
            // Email tables carry a style attribute, so an opening tag with attributes counts too.
            // 메일의 표는 style 속성을 달고 나오니 속성이 붙은 여는 태그도 센다.
            output.matches("<table>").count() + output.matches("<table ").count()
        } else if channel == Channel::NotionMarkdown {
            notion_table_count(output)
        } else {
            output.split(PART_SEPARATOR).map(gfm_table_count).sum::<usize>()
        };
        if got < want {
            out.push(Finding {
                rule: Rule::TableMisaligned,
                detail: format!("표가 표로 남지 않았다 — 원문 {want}개, 출력 {got}개"),
            });
        }
        return;
    }
    // **코드 블록 안의 표는 표가 아니다.** 마크다운 표를 코드로 보여 주는 문서가 있고,
    // 그건 원문 그대로 나가는 것이 맞다. 여기를 안 걸러내면 정상 통과를 고장으로 신고한다.
    // 입력에서 코드였던 줄을 기억해 두었다가, 그 줄로 시작하는 덩어리는 건너뛴다.
    let verbatim: std::collections::HashSet<String> =
        verbatim_chunks(input).into_iter().map(|c| c.trim().to_string()).collect();
    // **조각마다 따로 본다.** 조각은 각각 독립된 메시지다. 이어 붙여 놓고 보면
    // 조각 경계에서 만난 표 둘이 한 덩어리가 되어, 서로 다른 표의 열 너비를 견주게 된다.
    for part in output.split(PART_SEPARATOR) {
        tables_in_part(part, channel, &verbatim, out);
    }
}

fn tables_in_part(
    part: &str,
    channel: Channel,
    verbatim: &std::collections::HashSet<String>,
    out: &mut Vec<Finding>,
) {
    let text = unescape_for_width(part, channel);
    let lines: Vec<&str> = text.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let pipes = lines[i].matches('|').count();
        if pipes == 0 {
            i += 1;
            continue;
        }
        let mut j = i;
        while j < lines.len() && lines[j].matches('|').count() == pipes {
            j += 1;
        }
        let block = &lines[i..j];
        // 표로 보려면 구분선이 있어야 한다. 없으면 `|` 가 든 산문일 뿐이다.
        let looks_like_table = block.len() >= 3
            && block[1..2].iter().any(|l| is_delimiter(l))
            && !verbatim.contains(block[0].trim());
        if looks_like_table {
            check_columns(block, out);
        }
        i = j.max(i + 1);
    }
}

/// GFM 표의 개수 — 머리글 줄 바로 다음에 구분선이 오는 자리를 센다.
///
/// 펜스 안은 세지 않는다. 입력에서는 코드 블록에 적힌 표가 출력에서도 코드로 남는 것이
/// 맞아서고, 출력에서는 고정폭으로 내려간 표가 바로 펜스 안에 있어서다 — 그걸 세면
/// 표를 잃은 출력이 통과한다.
fn gfm_table_count(text: &str) -> usize {
    let lines: Vec<&str> = text.lines().collect();
    let mut n = 0;
    let mut fenced = false;
    let mut in_table = false;
    for (i, line) in lines.iter().enumerate() {
        let t = line.trim_start();
        if t.starts_with("```") || t.starts_with("~~~") {
            fenced = !fenced;
            in_table = false;
            continue;
        }
        if fenced {
            continue;
        }
        if !line.contains('|') {
            in_table = false;
            continue;
        }
        if !in_table && is_delimiter(line) && i > 0 && lines[i - 1].contains('|') {
            n += 1;
            in_table = true;
        }
    }
    n
}

fn is_delimiter(line: &str) -> bool {
    let t = line.trim();
    t.contains('-') && t.chars().all(|c| matches!(c, '-' | ':' | '|' | '+' | ' ' | '\t'))
}

fn check_columns(block: &[&str], out: &mut Vec<Finding>) {
    // 줄 끝 공백은 재지 않는다. 마지막 열의 오른쪽 여백은 화면에 아무 일도 하지 않으므로
    // 구현마다 붙이기도 안 붙이기도 한다 — 그걸 어긋남으로 볼 이유가 없다.
    let rows: Vec<Vec<usize>> = block
        .iter()
        .map(|l| l.trim_end().split('|').map(str_width).collect())
        .collect();
    let cols = rows.iter().map(Vec::len).min().unwrap_or(0);
    for c in 0..cols.saturating_sub(1) {
        let first = rows[0][c];
        for (r, row) in rows.iter().enumerate().skip(1) {
            if row[c] != first {
                out.push(Finding {
                    rule: Rule::TableMisaligned,
                    detail: format!(
                        "{}번 열의 표시 폭이 다르다 — 머리글 {}칸, {}번 줄 {}칸\n      {}\n      {}",
                        c, first, r + 1, row[c], block[0].trim_end(), block[r].trim_end()
                    ),
                });
                return;
            }
        }
    }
}

/// 폭을 재기 전에 화면에 안 보이는 것을 걷어낸다.
///
/// `&amp;` 는 화면에서 한 칸이지 다섯 칸이 아니고, `<pre>` 는 아예 0 칸이다.
/// 이걸 안 하면 표 첫 줄만 태그 길이만큼 넓게 재서, 맞는 표를 어긋났다고 신고한다.
fn unescape_for_width(text: &str, channel: Channel) -> String {
    if channel != Channel::TelegramHtml {
        return text.to_string();
    }
    let ch: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < ch.len() {
        if ch[i] == '<' {
            // **주석은 내용이 아니다.** `<!-- … -->` 안의 낱말은 화면에 안 보이는
            // 것이 맞으니, 지운 출력을 손실로 세지 않는다.
            if ch[i..].starts_with(&['<', '!', '-', '-']) {
                if let Some(len) = ch[i + 4..].windows(3).position(|w| w == ['-', '-', '>']) {
                    i += 4 + len + 3;
                    continue;
                }
            }
            if let Some((_, _, end)) = emphasis::parse_tag(&ch, i) {
                i = end;
                continue;
            }
        }
        if ch[i] == '&' {
            if let Some((c, end)) = emphasis::parse_entity(&ch, i) {
                out.push(c);
                i = end;
                continue;
            }
        }
        out.push(ch[i]);
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 외부 구현의 html 출력을 잴 때 — href 는 값 자체로 보고, 다른 속성에 끼운 안전한 문자열에
    /// 속지 않는다. 코어가 허용하는 앞 공백 주소는 거짓 경보가 아니다.
    #[test]
    fn browser_href_is_checked_by_its_value() {
        let unsafe_link = check("[x](y)", "<p><a href=\"javascript:x\" title='href=\"https://\"'>x</a></p>", Channel::Html);
        assert!(unsafe_link.iter().any(|f| f.detail.contains("안전하지 않은 링크")), "{unsafe_link:?}");
        let spaced = check("[x](y)", "<p><a href=\" https://a.com\">x</a></p>", Channel::Html);
        assert!(!spaced.iter().any(|f| f.detail.contains("안전하지 않은 링크")), "{spaced:?}");
    }

    /// A page the way Streamdown lays it out: boxes, icon buttons, a link drawn as a button, a `<span>` per line.
    /// Streamdown 이 그리는 모양의 화면 — 상자, 아이콘 버튼, 버튼으로 그린 링크, 줄마다 `<span>`.
    const WRAPPED_INPUT: &str =
        "**굵게**와 [링크](https://a.test/p)를 쓴다\n\n| 가 | 나 |\n|---|---|\n| 1 | 2 |\n\n```js\nconst one\nreturn two\n```\n";
    const WRAPPED: &str = concat!(
        r#"<div class="space-y-4"><p><strong>굵게</strong>와 "#,
        r#"<button data-href="https://a.test/p" type="button">링크</button>를 쓴다</p>"#,
        r#"<div><div><button title="Copy table"><svg><path d="M0 0"></path></svg></button></div>"#,
        "<table><thead><tr><th>가</th><th>나</th></tr></thead>",
        "<tbody><tr><td>1</td><td>2</td></tr></tbody></table></div>",
        r#"<div><div><span>js</span></div><pre><code><span class="block"><span>const one</span></span>"#,
        r#"<span class="block"><span>return two</span></span></code></pre></div></div>"#,
    );

    #[test]
    fn page_parts_are_read_past_only_when_asked() {
        let ignoring = check_ignoring_wrappers(WRAPPED_INPUT, WRAPPED, Channel::Html);
        assert!(ignoring.is_empty(), "{ignoring:?}");
        let short = WRAPPED.replacen("></path></svg>", "/><svg/></svg>", 1);
        assert_eq!(check_ignoring_wrappers(WRAPPED_INPUT, &short, Channel::Html).len(), 0, "{short}");
        let plain = check(WRAPPED_INPUT, WRAPPED, Channel::Html);
        assert!(plain.iter().any(|f| f.rule == Rule::DisallowedTag));
        assert!(plain.iter().any(|f| f.rule == Rule::TextLoss), "붙어 버린 코드 줄이 안 잡혔다");
    }

    #[test]
    fn faults_inside_page_parts_are_still_caught() {
        for (from, to, rule) in [
            ("<strong>굵게</strong>", "굵게", Rule::EmphasisRange),
            ("<strong>굵게</strong>", "**굵게**", Rule::StrayMarker),
            ("return two", "", Rule::TextLoss),
            ("<table>", "", Rule::TableMisaligned),
            (r#"<div class="space-y-4">"#, r#"<div onclick="x()">"#, Rule::DisallowedTag),
            ("<p>", "<script></script><p>", Rule::DisallowedTag),
            ("<svg>", r#"<svg onload="x()">"#, Rule::DisallowedTag),
            ("<svg>", "<svg><script></script>", Rule::DisallowedTag),
            ("<svg>", r#"<svg><path href="javascript:x"/>"#, Rule::DisallowedTag),
            ("<svg>", "<svg><g>", Rule::UnclosedTag),
            ("<svg>", "<svg>\0", Rule::UnclosedTag),
            ("</pre></div></div>", "</pre></div>", Rule::UnclosedTag),
        ] {
            let broken = WRAPPED.replacen(from, to, 1);
            assert_ne!(broken, WRAPPED, "{from} 이 없다");
            let found = check_ignoring_wrappers(WRAPPED_INPUT, &broken, Channel::Html);
            assert!(found.iter().any(|f| f.rule == rule), "{from} → {to}: {found:?}");
        }
    }

    /// 목록 번호를 걷을 때 코드펜스 안의 `1.` 은 내용이라 남긴다.
    #[test]
    fn list_numbers_inside_fences_are_content() {
        assert_eq!(strip_list_numbers("1. 목록\n```text\n1. 첫 단계\n```\n"), "목록\n```text\n1. 첫 단계\n```\n");
    }

    const INVERTED_INPUT: &str = "공개 채널**이다. 글 내용이 아니라\n**신분 공개 + 시점의 조합**이 판단 대상";

    /// 원본 고장 그대로. **채점기가 이걸 못 잡으면 나머지는 의미가 없다.**
    #[test]
    fn catches_the_inverted_emphasis_range() {
        let broken = "공개 채널<b>이다. 글 내용이 아니라\n</b>신분 공개 + 시점의 조합**이 판단 대상";
        let f = check(INVERTED_INPUT, broken, Channel::TelegramHtml);
        assert!(f.iter().any(|x| x.rule == Rule::EmphasisRange), "{f:?}");
        assert!(f.iter().any(|x| x.rule == Rule::StrayMarker), "{f:?}");
    }

    #[test]
    fn accepts_the_repaired_output() {
        let good = "공개 채널이다. 글 내용이 아니라\n<b>신분 공개 + 시점의 조합</b>이 판단 대상";
        let f = check(INVERTED_INPUT, good, Channel::TelegramHtml);
        assert!(f.is_empty(), "{f:?}");
    }

    #[test]
    fn catches_unclosed_and_disallowed_tags() {
        let f = check("가", "<b>가", Channel::TelegramHtml);
        assert!(f.iter().any(|x| x.rule == Rule::UnclosedTag), "{f:?}");
        let f = check("가", "<h1>가</h1>", Channel::TelegramHtml);
        assert!(f.iter().any(|x| x.rule == Rule::DisallowedTag), "{f:?}");
    }

    /// void 요소는 닫는 짝이 없는 것이 **정상**이다.
    ///
    /// 텔레그램은 이것들을 안 받으므로 `DisallowedTag` 로는 남아야 하고, 거기에
    /// `UnclosedTag` 까지 더하면 같은 사실을 두 번 신고하는 것이라 `<br>` 을 내보내는
    /// 구현이 실제보다 나빠 보인다.
    #[test]
    fn void_elements_are_disallowed_but_not_unclosed() {
        for tag in ["<br>", "<hr>", "<input>", "<img src=\"x\">"] {
            let out = format!("가{tag}나");
            let f = check("가나", &out, Channel::TelegramHtml);
            assert!(
                f.iter().any(|x| x.rule == Rule::DisallowedTag),
                "{tag} 가 허용 안 되는 태그로 안 잡힌다: {f:?}"
            );
            assert!(
                !f.iter().any(|x| x.rule == Rule::UnclosedTag),
                "{tag} 를 안 닫혔다고 세고 있다: {f:?}"
            );
        }
        // 짝이 있는 태그가 안 닫힌 것은 여전히 잡는다 — 예외가 너무 넓어지지 않았는지 본다.
        let f = check("가", "<b>가", Channel::TelegramHtml);
        assert!(f.iter().any(|x| x.rule == Rule::UnclosedTag), "{f:?}");
    }

    #[test]
    fn catches_raw_angle_bracket() {
        let f = check("a < b", "a < b", Channel::TelegramHtml);
        assert!(f.iter().any(|x| x.rule == Rule::RawHtmlChar), "{f:?}");
    }

    #[test]
    fn catches_over_limit() {
        let long = "가".repeat(5000);
        let f = check(&long, &long, Channel::TelegramHtml);
        assert!(f.iter().any(|x| x.rule == Rule::OverLimit), "{f:?}");
        // NUL 로 나뉘어 있으면 조각마다 잰다.
        let split = format!("{}\0{}", "가".repeat(2500), "가".repeat(2500));
        let f = check(&long, &split, Channel::TelegramHtml);
        assert!(!f.iter().any(|x| x.rule == Rule::OverLimit), "{f:?}");
    }

    /// 문자 수로 맞춘 표. 한글 열이 밀린다.
    #[test]
    fn catches_table_aligned_by_char_count() {
        let by_chars = "환경   | 재현\n------ | ----\n스테이징 | 예\n로컬   | 아니오\n";
        let f = check("", by_chars, Channel::Plain);
        assert!(f.iter().any(|x| x.rule == Rule::TableMisaligned), "{f:?}");

        let by_width = "환경       | 재현  \n---------- | ------\n스테이징   | 예    \n로컬       | 아니오\n";
        let f = check("", by_width, Channel::Plain);
        assert!(!f.iter().any(|x| x.rule == Rule::TableMisaligned), "{f:?}");
    }

    /// 표를 직접 그리는 채널 — 폭이 아니라 표가 남았는지를 본다.
    #[test]
    fn native_table_channel_wants_the_table_kept() {
        let input = "| 환경 | 재현 |\n|---|---|\n| 스테이징 | 예 |\n";
        let kept = "| 환경 | 재현 |\n| --- | --- |\n| 스테이징 | 예 |";
        let f = check(input, kept, Channel::SlackMarkdown);
        assert!(!f.iter().any(|x| x.rule == Rule::TableMisaligned), "{f:?}");

        let fenced = "```\n환경     | 재현\n-------- | ----\n스테이징 | 예\n```";
        let f = check(input, fenced, Channel::SlackMarkdown);
        assert!(f.iter().any(|x| x.rule == Rule::TableMisaligned), "{f:?}");

        // 코드 블록 안에 적힌 표는 표가 아니다 — 그대로 코드로 나가면 정상이다.
        let quoted = "```\n| a | b |\n|---|---|\n| 1 | 2 |\n```\n";
        let f = check(quoted, quoted, Channel::SlackMarkdown);
        assert!(!f.iter().any(|x| x.rule == Rule::TableMisaligned), "{f:?}");
    }

    #[test]
    fn prose_with_a_pipe_is_not_a_table() {
        let f = check("", "a | b 는 표가 아니다\n다음 줄 | 도\n또 | 한", Channel::Plain);
        assert!(f.is_empty(), "{f:?}");
    }

    #[test]
    fn slack_keeps_markers_but_they_must_pair() {
        let f = check("**굵게** 다", "**굵게** 다", Channel::SlackMarkdown);
        assert!(f.is_empty(), "{f:?}");
        let f = check("**굵게** 다", "**굵게 다", Channel::SlackMarkdown);
        assert!(f.iter().any(|x| x.rule == Rule::StrayMarker), "{f:?}");
    }

    /// **내용이 살아남았는가.** 강조가 맞고 태그가 균형이어도 잘려 나가면 소용없다.
    #[test]
    fn truncated_output_is_caught_even_when_everything_else_is_valid() {
        let input = "앞부분은 멀쩡하다. **강조**도 있다.\n\n뒷부분은 잘려 나간다. 중요한 내용.";
        // 한도 때문에 뒤를 버린 출력 — 다른 규칙에는 하나도 안 걸린다.
        let cut = "앞부분은 멀쩡하다. <b>강조</b>도 있다.";
        let f = check(input, cut, Channel::TelegramHtml);
        assert!(f.iter().any(|x| x.rule == Rule::TextLoss), "{f:?}");
        assert!(f.iter().all(|x| x.rule == Rule::TextLoss), "다른 규칙에는 안 걸려야 한다: {f:?}");

        // 다 옮긴 출력은 조용하다. 불릿이 바뀌거나 표가 다시 정렬돼도 낱말은 그대로다.
        let whole = "앞부분은 멀쩡하다. <b>강조</b>도 있다.\n\n뒷부분은 잘려 나간다. 중요한 내용.";
        assert!(check(input, whole, Channel::TelegramHtml).is_empty());
        assert!(check("- 항목 하나", "• 항목 하나", Channel::Plain).is_empty());
    }

    #[test]
    fn empty_output_for_nonempty_input_is_a_failure() {
        let f = check("내용이 있다", "   ", Channel::Plain);
        assert!(f.iter().any(|x| x.rule == Rule::EmptyOutput), "{f:?}");
    }
    /// **정상적인 분할은 손실이 아니다.** 띄어쓰기 없는 한자 문단이 한도를 넘어
    /// 나뉘면 경계에 걸친 조각이 양쪽으로 끊긴다 — 그걸 손실로 세면 안 된다.
    #[test]
    fn part_boundary_is_not_text_loss() {
        let whole: String = (0x4E00u32..0x4E00 + 5000).filter_map(char::from_u32).collect();
        let half = whole.chars().count() / 2;
        let a: String = whole.chars().take(half).collect();
        let b: String = whole.chars().skip(half).collect();
        let split = format!("{a}\0{b}");
        let f = check(&whole, &split, Channel::TelegramHtml);
        assert!(!f.iter().any(|x| x.rule == Rule::TextLoss), "{f:?}");

        // 그래도 경계 밖에서 잘라 내면 잡힌다.
        let cut = format!("{a}\0{}", b.chars().take(10).collect::<String>());
        let f = check(&whole, &cut, Channel::TelegramHtml);
        assert!(f.iter().any(|x| x.rule == Rule::TextLoss), "{f:?}");
    }

    /// **몇 번 나왔는지까지 본다.** 한 번만 남겨도 통과면, 반복되는 목록의 뒤쪽을
    /// 잘라 내는 구현이 그대로 통과한다.
    #[test]
    fn repeated_words_must_survive_as_many_times() {
        let input = "중요한 항목 하나\n중요한 항목 둘\n중요한 항목 셋";
        let cut = "중요한 항목 하나\n항목 둘\n항목 셋";
        let f = check(input, cut, Channel::Plain);
        assert!(f.iter().any(|x| x.rule == Rule::TextLoss), "{f:?}");
        assert!(check(input, input, Channel::Plain).is_empty());
    }

    /// 입력과 출력에서 **같은 자리를 빼야** 없던 손실이 안 생긴다.
    #[test]
    fn url_stripping_does_not_move_word_boundaries() {
        // 링크 뒤에 조사가 붙는다. 입력은 `[안전 시트]의`, 출력은 `안전 시트의` 다.
        let input = "[안전 시트](https://example.com/seat)의 설치 방법";
        let out = "<a href=\"https://example.com/seat\">안전 시트</a>의 설치 방법";
        assert!(check(input, out, Channel::TelegramHtml).is_empty());

        // 주소 뒤에 태그가 바로 붙어도 속성 이름이 본문 낱말로 둔갑하지 않는다.
        let input = "예: https://bank.example/#<form action=\"https://x\" method=\"POST\">";
        let out = "예: https://bank.example/#&lt;form action=&quot;https://x&quot; method=&quot;POST&quot;&gt;";
        let f = check(input, out, Channel::TelegramHtml);
        assert!(!f.iter().any(|x| x.rule == Rule::TextLoss), "{f:?}");
    }

    /// **한 글자와 이모지도 내용이다.** 짧은 선택지·등급·이모지만 있는 줄이 사라져도
    /// 잡혀야 한다.
    #[test]
    fn single_characters_and_emoji_are_content() {
        let f = check("선택지는 A B C 셋이다", "선택지는 A 셋이다", Channel::Plain);
        assert!(f.iter().any(|x| x.rule == Rule::TextLoss), "{f:?}");

        let f = check("배포 끝\n\n🎉 🚀", "배포 끝", Channel::Plain);
        assert!(f.iter().any(|x| x.rule == Rule::TextLoss), "{f:?}");

        // 다 옮기면 조용하다.
        assert!(check("배포 끝\n\n🎉 🚀", "배포 끝\n\n🎉 🚀", Channel::Plain).is_empty());
    }

    /// 링크를 걷어낸 자리에 경계가 남는지는 **채널이 정한다.** 같은 입력을 텔레그램은
    /// 문단에서 붙여 내고 표 안에서는 띄어서 낸다 — 한쪽 읽기로만 보면 다른 쪽이
    /// 통째로 거짓 경보가 된다.
    #[test]
    fn link_markup_boundaries_are_read_both_ways() {
        let input = "[안전 시트](https://example.com/seat)의 설치";
        // 문단: 태그를 지우면 조사가 붙는다
        assert!(check(input, "<a href=\"https://example.com/seat\">안전 시트</a>의 설치", Channel::TelegramHtml)
            .is_empty());
        // 표 안: 링크가 `텍스트 (주소)` 로 풀려서 조사가 떨어진다
        assert!(check(input, "안전 시트 (https://example.com/seat)의 설치", Channel::TelegramHtml)
            .is_empty());

        // 대괄호가 낱말을 가르던 자리도 같다. `See[패널` → `See패널`
        let input = "shield panel. See[패널 - 에어로 실드](https://example.com/p)";
        assert!(check(input, "shield panel. See패널 - 에어로 실드", Channel::Plain).is_empty());

        // 그래도 진짜로 빠지면 잡힌다.
        let f = check(input, "shield panel. See", Channel::Plain);
        assert!(f.iter().any(|x| x.rule == Rule::TextLoss), "{f:?}");
    }

    /// 조각 하나가 곧 메시지 하나다. **경계를 가로지른 태그는 양쪽 다 깨진 HTML 이다.**
    #[test]
    fn a_tag_split_across_parts_is_broken_in_both() {
        let split = "앞 <a \0href=\"https://example.com\">뒤</a>";
        let f = check("앞 [뒤](https://example.com)", split, Channel::TelegramHtml);
        assert!(f.iter().any(|x| x.rule == Rule::UnclosedTag || x.rule == Rule::RawHtmlChar), "{f:?}");

        // 조각마다 닫고 다시 열면 조용하다.
        let ok = "앞 <b>굵게</b>\0<b>이어서</b> 뒤";
        let f = check("앞 **굵게 이어서** 뒤", ok, Channel::TelegramHtml);
        assert!(!f.iter().any(|x| x.rule == Rule::UnclosedTag), "{f:?}");
    }

    /// **저자가 남긴 짝 없는 마커는 우리 잘못이 아니다.** 입력에 이미 짝 없이 서 있던
    /// 것을 그대로 내보내는 것은 충실한 전달이다 — 우리가 새로 만든 것만 신고한다.
    #[test]
    fn a_marker_already_unpaired_in_the_input_is_not_ours() {
        let input = "앞 ``` 뒤에 **굵게** 가 온다";
        let kept = "앞 ``` 뒤에 **굵게** 가 온다";
        assert!(
            !check(input, kept, Channel::SlackMarkdown)
                .iter()
                .any(|x| x.rule == Rule::StrayMarker),
            "저자가 쓴 백틱을 그대로 냈을 뿐이다"
        );

        // 우리가 새로 만든 짝 없는 마커는 잡힌다.
        let broke = "앞 ``` 뒤에 **굵게 가 온다";
        let f = check(input, broke, Channel::SlackMarkdown);
        assert!(f.iter().any(|x| x.rule == Rule::StrayMarker), "{f:?}");
    }

    /// **조각 경계에서 갈라진 범위는 좁아진 것이 아니다.** 한도를 넘겨 나눌 때 열린
    /// 태그는 조각 끝에서 닫고 다음 조각에서 다시 열린다.
    #[test]
    fn a_span_split_at_a_part_boundary_is_not_narrower() {
        let input = "`reverseForm(options?: ReverseFormOptions): string` 를 쓴다";
        let split = "<code>reverseForm(options?: </code>\0<code>ReverseFormOptions): string</code> 를 쓴다";
        let f = check(input, split, Channel::TelegramHtml);
        assert!(!f.iter().any(|x| x.rule == Rule::EmphasisRange), "{f:?}");

        // 경계와 무관하게 진짜로 좁아진 것은 그대로 잡힌다.
        let cut = "<code>reverseForm(options?: </code> 를 쓴다";
        let f = check(input, cut, Channel::TelegramHtml);
        assert!(f.iter().any(|x| x.rule == Rule::EmphasisRange), "{f:?}");
    }

    /// 경계에서 우연히 이웃한 두 범위를 **하나로 붙여 읽으면 안 된다.**
    #[test]
    fn two_spans_meeting_at_a_boundary_stay_separate() {
        let input = "**앞 제목:**\n\n**뒤 제목:** 내용";
        let split = "<b>앞 제목:</b>\0<b>뒤 제목:</b> 내용";
        let f = check(input, split, Channel::TelegramHtml);
        assert!(!f.iter().any(|x| x.rule == Rule::EmphasisRange), "{f:?}");
    }

    /// 이어 붙인 쪽을 더할 때 **그대로인 범위까지 한 번 더 넣으면 안 된다.**
    /// 같은 범위 하나가 원문의 두 자리를 채워서, 정작 강조를 잃은 쪽이 통과한다.
    #[test]
    fn a_span_is_not_counted_twice_across_parts() {
        let f = check("**굵게** 그리고 **굵게**", "<b>굵게</b>\0그리고 굵게", Channel::TelegramHtml);
        assert!(f.iter().any(|x| x.rule == Rule::EmphasisRange), "{f:?}");
    }

    /// An entity reference is the character it stands for, whether the channel keeps it or decodes it.
    /// 엔티티 참조는 그것이 가리키는 글자다. 채널이 그대로 두든 풀든 같다.
    #[test]
    fn entity_references_are_read_as_characters() {
        let input = "it&#39;s **A&amp;B** &lt;이름&gt; 확인";
        for (out, channel) in [
            ("it's <b>A&amp;B</b> &lt;이름&gt; 확인", Channel::TelegramHtml),
            ("it's A&B <이름> 확인", Channel::Plain),
            (input, Channel::GithubMarkdown),
        ] {
            let f = check(input, out, channel);
            assert!(f.is_empty(), "{channel:?}: {f:?}");
        }
        assert!(check(input, "it's A&B <이름>", Channel::Plain).iter().any(|x| x.rule == Rule::TextLoss));
        // Escaped twice: the emphasis no longer covers the same text.
        // 두 번 이스케이프하면 강조가 덮는 글이 달라진다.
        let twice = "it's <b>A&amp;amp;B</b> &lt;이름&gt; 확인";
        assert!(!check(input, twice, Channel::TelegramHtml).is_empty());
    }

    /// 태그를 지운 자리도 **붙여 읽을지 띄어 읽을지 그 자리만 봐서는 모른다.**
    #[test]
    fn a_removed_tag_boundary_is_read_both_ways() {
        // 코드 안의 `<br/>` 은 글자다. 출력은 escape 해서 내보내므로 낱말이 갈린다.
        let input = "도표: SQLite<br/>메타데이터 를 쓴다";
        let out = "도표: SQLite&lt;br/&gt;메타데이터 를 쓴다";
        let f = check(input, out, Channel::TelegramHtml);
        assert!(!f.iter().any(|x| x.rule == Rule::TextLoss), "{f:?}");

        // 강조 태그는 붙여 읽어야 맞는다.
        assert!(!check("**굵게**이다", "<b>굵게</b>이다", Channel::TelegramHtml)
            .iter()
            .any(|x| x.rule == Rule::TextLoss));

        // 경계에서 떨어진 내용이 빠지면 그대로 잡힌다.
        let f = check("도표: SQLite<br/>메타데이터 를 쓴다 뒷문장도 있다", out, Channel::TelegramHtml);
        assert!(f.iter().any(|x| x.rule == Rule::TextLoss), "{f:?}");
    }

    /// 주소가 어디서 끝나는지를 **입력과 출력이 같은 자리에서** 봐야 한다.
    #[test]
    fn a_bare_address_ends_where_the_prose_starts() {
        // 조사가 주소에 바로 붙는다. 입력은 `)` 로, 출력은 한글로 끝을 안다.
        let input = "자세한 내용은 [https://example.com/a](https://example.com/a)에서 본다";
        let out = "자세한 내용은 https://example.com/a에서 본다";
        assert!(!check(input, out, Channel::Plain).iter().any(|x| x.rule == Rule::TextLoss));

        // `(으)로` 처럼 괄호가 바로 붙는 경우도 같다.
        let input = "[https://example.com/b](https://example.com/b)(으)로 간다";
        let out = "https://example.com/b(으)로 간다";
        assert!(!check(input, out, Channel::Plain).iter().any(|x| x.rule == Rule::TextLoss));
    }

    /// 속성 값도 본문과 **같은 잣대로** 씻는다.
    ///
    /// 여기만 `_` 를 남기면 입력의 `csrf_token` 이 출력에서는 `csrftoken` 이 되어,
    /// 멀쩡한 낱말이 사라진 것으로 잡힌다.
    #[test]
    fn alt_counts_only_on_tags_that_show_it() {
        // `div` 의 `alt` 는 화면에 안 보인다 — 그 태그를 벗긴 출력은 손실이 아니다.
        let f = check("<div style=\"padding: 4px;\" alt=\"stainless\">\n본문", "본문", Channel::Plain);
        assert!(!f.iter().any(|x| x.rule == Rule::TextLoss), "{f:?}");
        // `img` 의 `alt` 는 내용이다.
        let f = check("<img alt=\"로고 그림\" src=\"https://x.test/a.png\">", "https://x.test/a.png", Channel::Plain);
        assert!(f.iter().any(|x| x.rule == Rule::TextLoss), "{f:?}");
    }

    #[test]
    fn attribute_values_are_washed_like_prose() {
        let input = "설명\n\n```html\n<input name = \"csrf_token\" value = \"tok_1234\" />\n```\n";
        let out = "설명\n\n<pre><code class=\"language-html\">&lt;input name = \"csrf_token\" value = \"tok_1234\" /&gt;</code></pre>";
        let f = check(input, out, Channel::TelegramHtml);
        assert!(!f.iter().any(|x| x.rule == Rule::TextLoss), "{f:?}");
    }

    /// **저자가 `\*` 로 이스케이프해 둔 마커는 글자다.** 코어가 이스케이프를 풀어 내보내므로
    /// 출력에는 맨몸 `*` 로 남는데, 우리가 변환 못 한 마커가 아니다.
    #[test]
    fn an_escaped_marker_is_not_a_stray_marker() {
        let f = check(r"곱하기는 2 \* 3 이다", "곱하기는 2 * 3 이다", Channel::Plain);
        assert!(!f.iter().any(|x| x.rule == Rule::StrayMarker), "{f:?}");
        assert!(!f.iter().any(|x| x.rule == Rule::TextLoss), "{f:?}");

        // 이스케이프해 둔 것보다 많이 남으면 그건 우리 것이다.
        let f = check(r"곱하기는 2 \* 3 이고 **굵게** 다", "곱하기는 2 * 3 이고 **굵게 다", Channel::Plain);
        assert!(f.iter().any(|x| x.rule == Rule::StrayMarker), "{f:?}");

        // **런 길이가 맞아야 면제된다.** 따로 떨어진 `\*` 둘이 엉뚱한 `**` 를 덮어 주면
        // 안 된다.
        let f = check(r"\* 과 \* 는 글자", "* 과 * 는 **글자", Channel::Plain);
        assert!(f.iter().any(|x| x.rule == Rule::StrayMarker), "{f:?}");
    }


    /// 노션은 원문 범위를 줄에서 나눠 잰다 — 코어가 강조를 줄마다 닫는다.
    #[test]
    fn notion_measures_emphasis_per_line() {
        let f = check("**줄을\n넘는 굵게**", "**줄을**\n**넘는 굵게**", Channel::NotionMarkdown);
        assert!(f.is_empty(), "{f:?}");
        // 원래 줄마다 따로 쓴 강조는 그대로 통과한다(한 범위로 이으면 거짓 실패였다).
        let f = check("**a**\n**b**", "**a**\n**b**", Channel::NotionMarkdown);
        assert!(f.is_empty(), "{f:?}");
        // 한 줄의 강조를 잃으면 잡는다.
        let f = check("**줄을\n넘는 굵게**", "**줄을**\n넘는 굵게", Channel::NotionMarkdown);
        assert!(f.iter().any(|x| x.rule == Rule::EmphasisRange), "{f:?}");
    }

    /// 한도로 나눈 노션 표는 하나로 센다 — 따로 세면 다른 표가 사라진 것이 묻힌다.
    #[test]
    fn notion_split_table_counts_once() {
        let t = "<table header-row=\"true\">\n<tr>\n<td>a</td>\n</tr>\n</table>";
        assert_eq!(notion_table_count(&format!("{t}\n\n{t}")), 1);
        assert_eq!(notion_table_count(&format!("{t}{PART_SEPARATOR}{t}")), 1);
        assert_eq!(notion_table_count(&format!("{t}\n\n글\n\n{t}")), 2);
    }
}
