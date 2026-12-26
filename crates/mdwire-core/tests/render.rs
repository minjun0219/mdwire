//! 공개 API 의 행동. 코퍼스가 "실제로 겪은 고장"을 지킨다면, 여기는 규칙이 규칙대로
//! 도는지를 본다.

use mdwire::{render, Channel, Streamer};

fn one(input: &str, channel: Channel) -> String {
    let parts = render(input, channel);
    assert!(parts.len() <= 1, "이 입력은 나뉠 길이가 아니다: {parts:?}");
    parts.into_iter().next().unwrap_or_default()
}

fn tg(input: &str) -> String {
    one(input, Channel::TelegramHtml)
}

// ── 복구 ────────────────────────────────────────────────────────────────

#[test]
fn emphasis_spanning_a_line_break_is_one_range() {
    // 실제 모양(LLM 산출물 85줄 중 78줄) — 여는 마커는 보통 자리, 닫는 마커는 다음 줄.
    assert_eq!(
        tg("이번 주 결론은 **배포를 금요일에\n하지 않는다** 이고, 예외는 없다."),
        "이번 주 결론은 <b>배포를 금요일에\n하지 않는다</b> 이고, 예외는 없다."
    );
    // 정규식 변환기가 뒤집던 인위적 모양 — 줄 첫머리의 `**` 는 닫기가 아니라 **열기**다.
    // 먼저 열린 `채널**` 은 짝 잃은 마커라 버리고 둘째 줄이 온전한 굵게다. CommonMark 도
    // 슬랙(실측 2026-09-22)도 이렇게 읽는다 — 다른 점은 짝 잃은 `**` 를 글자로 남기지
    // 않는 것뿐이다.
    assert_eq!(
        tg("공개 채널**이다. 글 내용이 아니라\n**신분 공개 + 시점의 조합**이 판단 대상"),
        "공개 채널이다. 글 내용이 아니라\n<b>신분 공개 + 시점의 조합</b>이 판단 대상"
    );
}

#[test]
fn unclosed_emphasis_closes_at_block_end() {
    assert_eq!(tg("앞말 **굵은 꼬리"), "앞말 <b>굵은 꼬리</b>");
    // 블록을 넘지는 않는다. 다음 문단까지 굵어지면 뒤의 무관한 텍스트를 삼킨 것이다.
    assert_eq!(tg("**열고 끝\n\n다음 문단"), "<b>열고 끝</b>\n\n다음 문단");
}

#[test]
fn unclosed_code_fence_closes() {
    assert_eq!(tg("```\n코드 한 줄"), "<pre>코드 한 줄</pre>");
}

#[test]
fn lone_asterisks_stay_literal() {
    // `2 ** 3` 은 강조가 아니다. 추측으로 열었더라도 안 닫히면 되돌린다.
    assert_eq!(tg("2 ** 3 은 곱셈이 아니다"), "2 ** 3 은 곱셈이 아니다");
    // 홑마커 꼬리도 글자다 — 각주로 쓰인다.
    assert_eq!(tg("참고*"), "참고*");
}

/// **짝 잃은 `**` 는 버리고, 홑마커는 글자로 둔다.** 앞이 글자인 `**` 가 홀로 남을
/// 이유는 없다 — 닫으려던 마커고, 되돌리면 출력에 마커가 남는다. 홑마커는 다르다:
/// 각주(`참고*`)·글롭(`underfront.*`)·주석(`/* */`)으로 쓰이는 글자라 버리면 내용 손실이다.
/// 실측(LLM 산출물 430건)에서 사라진 별표는 전부 이쪽이었다.
#[test]
fn an_orphaned_double_marker_is_dropped_but_a_single_stays() {
    assert_eq!(tg("온다* 뒤에 더 있다"), "온다* 뒤에 더 있다");
    assert_eq!(tg("꼬리**"), "꼬리");
    assert_eq!(tg("underfront.* (4개), minjunkim.* (3개)"), "underfront.* (4개), minjunkim.* (3개)");
    // 추측으로 연 것은 뒤의 마커가 닫지 않는다 — 주석의 별표 둘 다 글자다. 그 뒤의
    // 진짜 기울임은 살아 있다.
    assert_eq!(tg("/* a */ 다음 *z* 끝"), "/* a */ 다음 <i>z</i> 끝");
    // 추측이 둘 겹쳐 있을 때 아래쪽이 물러나도 죽지 않는다 — 위쪽(홑마커)부터 정리한다.
    // `***` 는 어디에도 못 열린 한 덩어리라 셋 다 글자로 남는다 — 앞 조각 `**` 를 짝 잃은
    // 닫기로 보고 버리면 마스킹 번호(`4***-****`)의 별표가 사라진다.
    assert_eq!(tg("a*** **x"), "a*** <b>x</b>");
    // 마스킹 번호. 쪼갠 런의 남은 `*` 가 제 앞 별표를 앞 글자로 봐서 기울임을 열었다(실측).
    assert_eq!(tg("본인 4***-****-****-003* 확인"), "본인 4***-****-****-003* 확인");
    // 블록이 갈리면 강조는 넘어가지 않고, 넘어가려던 홑마커는 글자로 남는다.
    assert_eq!(
        tg("문단에서 *기울임이 열리고\n> 인용 줄이 온다* 뒤"),
        "문단에서 <i>기울임이 열리고</i>\n<blockquote>인용 줄이 온다* 뒤</blockquote>"
    );
}

#[test]
fn underscores_inside_identifiers_survive() {
    assert_eq!(tg("plain_text_name 은 그대로다"), "plain_text_name 은 그대로다");
}

/// 닫는 백틱을 찾을 때 **안 맞는 런은 통째로 건너뛴다.**
///
/// 한 글자씩 넘기면 길이 N+1 인 런 안에 길이 N 인 런이 들어 있는 꼴이 되어 그 안쪽에서
/// 잘못 닫힌다. CommonMark 스펙 테스트의 입력을 빌려 돌리다 잡았다.
#[test]
fn a_code_span_closes_on_a_run_of_the_same_length() {
    // 앞뒤 공백 하나는 마커와 떼어 놓으려고 끼운 것이라 내용이 아니다 — CommonMark 가
    // 한 쌍을 벗기라고 한다.
    assert_eq!(tg("` foo `` bar `"), "<code>foo `` bar</code>");
    assert_eq!(tg("` `` `"), "<code>``</code>");
    assert_eq!(tg("``백틱 ` 포함`` 밖"), "<code>백틱 ` 포함</code> 밖");
}

#[test]
fn markers_inside_code_are_text() {
    assert_eq!(tg("`**굵지 않다**` 그리고 밖"), "<code>**굵지 않다**</code> 그리고 밖");
}

/// **`**` 가 태그 채널의 출력에 남으면 그건 실패다.** 정상이라면 전부 변환됐어야 한다.
/// 이 고장이 몇 달을 간 이유가 "틀려도 채널이 200 을 준다" 였다.
#[test]
fn no_emphasis_marker_survives_into_tag_channels() {
    for input in [
        "공개 채널**이다. 글 내용이 아니라\n**신분 공개 + 시점의 조합**이 판단 대상",
        "**열기만** 하고 **닫지 않으면",
        "- **항목** 하나\n- 항목 **둘",
        "> 인용 안의 **강조**도",
        "# 헤딩의 **강조**",
    ] {
        for channel in [Channel::TelegramHtml, Channel::Plain] {
            let out = one(input, channel);
            assert!(!out.contains("**"), "{}: {out}", channel.name());
        }
    }
}

/// 한국어 출력에서 흔한 모양 — 강조 끝에 조사가 붙고 그 앞이 구두점이다.
///
/// CommonMark 은 "앞이 구두점이고 뒤가 글자면 닫을 수 없다"고 한다. 그 규칙을 그대로
/// 따르면 넷 다 안 닫히고 **강조가 블록 끝까지 번져 뒤의 무관한 텍스트를 삼킨다.**
#[test]
fn emphasis_closes_even_when_a_punctuation_precedes_the_marker() {
    assert_eq!(tg("**(중요)**이다"), "<b>(중요)</b>이다");
    assert_eq!(tg("**끝.**이라서 그렇다"), "<b>끝.</b>이라서 그렇다");
    assert_eq!(tg("**코드 `a`**였다"), "<b>코드 <code>a</code></b>였다");
    assert_eq!(
        tg("- 실패의 **99%가 `TIMEOUT`**이었고, 나머지는 달랐다"),
        "• 실패의 <b>99%가 <code>TIMEOUT</code></b>이었고, 나머지는 달랐다"
    );
}

/// 위 규칙을 풀면서도 **줄 첫머리의 여는 마커는 여전히 닫기가 아니어야 한다.**
/// 여기가 뒤집히면 그게 이 저장소가 존재하는 이유인 바로 그 고장이다 — 열기로 읽어
/// 먼저 열린 쪽을 물린다.
#[test]
fn a_marker_after_whitespace_still_never_closes() {
    assert_eq!(tg("채널**이다.\n**신분 공개**가 대상"), "채널이다.\n<b>신분 공개</b>가 대상");
    assert_eq!(tg("앞말 **강조**"), "앞말 <b>강조</b>");
}

/// 줄 넘는 강조는 **불릿 안에서도** 일어난다. 80열 wrap 은 항목이라고 봐주지 않는다.
/// 항목을 줄마다 끊으면 이 라이브러리의 첫 고장이 리스트 안에서만 그대로 남는다.
#[test]
fn emphasis_spans_a_wrapped_list_item() {
    assert_eq!(
        tg("- 앞말 **굵은 것이\n  다음 줄로 이어진다** 끝\n- 다음 항목"),
        "• 앞말 <b>굵은 것이\n  다음 줄로 이어진다</b> 끝\n• 다음 항목"
    );
    // 그래도 강조가 항목을 넘지는 않는다.
    assert_eq!(
        tg("- 열고 **안 닫음\n- 새 항목"),
        "• 열고 <b>안 닫음</b>\n• 새 항목"
    );
}

/// 물결표는 한국어에서 근사값과 범위에 늘 쓰인다. 취소선 입력은 `~~` 여야 한다 —
/// GFM 도 슬랙 `markdown_text` 도 그렇게 적는다.
#[test]
fn a_lone_tilde_is_text_not_strikethrough() {
    assert_eq!(tg("주행 ~40km 까지 ~22km 부족하다"), "주행 ~40km 까지 ~22km 부족하다");
    assert_eq!(tg("충전은 5~6월이다"), "충전은 5~6월이다");
    assert_eq!(tg("~~진짜 취소선~~ 이다"), "<s>진짜 취소선</s> 이다");
}

/// **취소선 표기는 채널마다 갈린다.** 하나로 뭉뚱그리면 한쪽은 취소선이 안 걸리고
/// 물결표만 보인다 — 슬랙 `markdown_text` 는 표준 마크다운이라 `~~` 를 받는다.
#[test]
fn strikethrough_uses_each_channels_own_syntax() {
    let input = "~~지난 계획~~ 은 접는다";
    assert_eq!(tg(input), "<s>지난 계획</s> 은 접는다");
    assert_eq!(one(input, Channel::SlackMarkdown), "~~지난 계획~~ 은 접는다");
    assert_eq!(one(input, Channel::Plain), "지난 계획 은 접는다");
    // 취소선 안의 강조도 살아남는다.
    assert_eq!(tg("~~취소선 안의 **굵게**~~"), "<s>취소선 안의 <b>굵게</b></s>");
}

/// 한도를 넘는 코드펜스를 쪼갤 때, 조각마다 `<pre><code class=…>` 가 제대로 닫히고
/// 다시 열려야 한다. 태그가 단어 경계에 걸려 추적을 놓치면 조각 하나가 통째로 깨진다.
#[test]
fn an_oversized_fence_keeps_its_tags_across_parts() {
    let body = (0..400).map(|i| format!("줄 {i} 내용이 길게 이어진다\n")).collect::<String>();
    let input = format!("```markdown\n{body}```\n");
    let parts = render(&input, Channel::TelegramHtml);
    assert!(parts.len() > 1);
    for part in &parts {
        assert!(part.chars().count() <= Channel::TelegramHtml.limit(), "{}자", part.chars().count());
        // balanced 는 여닫는 순서까지 본다 — `</pre>` 가 `</code>` 보다 먼저 오면 잡힌다.
        assert!(balanced(part), "조각이 깨졌다");
        assert!(part.starts_with("<pre>"), "이어지는 조각은 펜스를 다시 열어야 한다");
    }
}

/// 표는 **`|` 로 시작하는 줄**이면 앞 블록이 무엇이든 시작한다.
/// 빈 줄을 요구하면 인용문·리스트 바로 뒤에 붙은 표를 통째로 놓친다.
#[test]
fn a_table_can_start_right_after_any_block() {
    let table = "|  | 값 |\n|---|---|\n| 가 | 1 |";

    // 인용문 바로 뒤. 인용문을 닫고 표를 연다.
    let out = tg(&format!("> 인용이 먼저다.\n{table}"));
    assert!(out.starts_with("<blockquote>인용이 먼저다.</blockquote>"), "{out}");
    assert!(out.contains("<pre>"), "{out}");
    assert_eq!(out.matches("<blockquote>").count(), out.matches("</blockquote>").count());

    // 리스트 바로 뒤, 문단 바로 뒤.
    assert!(tg(&format!("- 항목\n{table}")).contains("<pre>"));
    assert!(tg(&format!("문단이 먼저다.\n{table}")).contains("<pre>"));

    // 문단 한가운데의 `|` 는 여전히 글자다.
    assert_eq!(one("문단 a | b 가 있다", Channel::Plain), "문단 a | b 가 있다");
}

#[test]
fn a_run_of_three_markers_leaves_nothing_behind() {
    // `***x***` 는 굵게 안에 기울임이다. 셋 중 무엇을 집든 별표가 출력에 남으면 실패다.
    assert_eq!(tg("***세 개 별표***"), "<b><i>세 개 별표</i></b>");
    assert_eq!(one("***세 개 별표***", Channel::SlackMarkdown), "***세 개 별표***");
    // 따로 적은 것과 같은 답이다.
    assert_eq!(tg("_**둘 다**_"), "<i><b>둘 다</b></i>");
    assert_eq!(tg("***여는 쪽만 셋**"), "<b><i>여는 쪽만 셋</i></b>");
    assert_eq!(tg("**닫는 쪽만 셋***"), "<b>닫는 쪽만 셋</b>");
}

#[test]
fn crlf_input_does_not_leak_carriage_returns() {
    let out = tg("윈도우 줄바꿈\r\n**굵게**\r\n");
    assert!(!out.contains('\r'), "{out:?}");
    assert_eq!(out, "윈도우 줄바꿈\n<b>굵게</b>");
}

/// `SPEC.md` 6절 — 각색은 하지 않는다. 체크박스를 ✅/⬜ 로 바꾸지 않는다.
#[test]
fn checkboxes_are_not_dressed_up() {
    assert_eq!(tg("- [ ] 안 한 일\n- [x] 한 일"), "• [ ] 안 한 일\n• [x] 한 일");
}

/// CJK 전반에서 닫는 마커가 먹어야 한다.
///
/// CommonMark 는 "앞이 구두점이고 뒤가 글자면 닫을 수 없다"고 정해 놨고, 중국어·일본어·
/// 한국어가 거기 정면으로 걸린다 — 셋 다 경계에 공백을 안 넣기 때문이다. 표준화 논의가
/// 진행 중인 알려진 결함이다(CommonMark 의 CJK-friendly 개정안).
#[test]
fn emphasis_closes_next_to_cjk_punctuation() {
    // 일본어 — 개정안 문서가 대표 예로 드는 모양
    assert_eq!(
        tg("**強調記号として認識されない。**この文のせいで。"),
        "<b>強調記号として認識されない。</b>この文のせいで。"
    );
    assert_eq!(tg("**「引用符」**です。"), "<b>「引用符」</b>です。");
    assert_eq!(tg("**（注釈）**は重要だ。"), "<b>（注釈）</b>は重要だ。");
    // 중국어
    assert_eq!(tg("**中文加粗，**后面接着中文。"), "<b>中文加粗，</b>后面接着中文。");
    // 한국어
    assert_eq!(tg("**끝.**이라서 그렇다."), "<b>끝.</b>이라서 그렇다.");
}

/// 따옴표로 시작하고 끝나는 강조 뒤에 조사가 붙는 모양.
///
/// **실제 글에서 아주 흔하다** — 인용을 굵게 처리하면 거의 항상 이 꼴이 된다.
/// 여는 쪽은 앞이 공백이라 문제가 없고, 닫는 쪽이 `"` 뒤 `로` 라서 CommonMark 가 막는다.
#[test]
fn emphasis_closes_after_a_quote_mark() {
    assert_eq!(
        tg(r#"잣대를 **"저자가 쓴 게 얼마나 살아남느냐"**로 둔다"#),
        r#"잣대를 <b>"저자가 쓴 게 얼마나 살아남느냐"</b>로 둔다"#
    );
    // 곡선 따옴표와 홑따옴표도 같다.
    assert_eq!(tg("**“곡선”**이라고"), "<b>“곡선”</b>이라고");
    assert_eq!(tg("**'홑'**을"), "<b>'홑'</b>을");
    // 닫는 마커 뒤가 마침표여도 닫힌다.
    assert_eq!(tg(r#"**"끝"**."#), r#"<b>"끝"</b>."#);
}

/// **복구 규칙은 언어를 가리지 않는다.**
///
/// CommonMark 의 CJK-friendly 개정안은 마커 뒤가 CJK 일 때만 닫게 해 주므로 영어에서는
/// 같은 모양이 그대로 깨진다. 우리 규칙은 "같은 종류가 열려 있고 앞이 공백이 아니면
/// 닫는다" 하나라서 언어와 무관하게 닫힌다 — 깨진 입력을 고치는 것이 목적이지
/// 특정 언어를 돕는 것이 목적이 아니다.
#[test]
fn the_repair_is_not_language_specific() {
    assert_eq!(tg(r#"the mark is **"what survives"**and not ours"#),
               r#"the mark is <b>"what survives"</b>and not ours"#);
    assert_eq!(tg("a **(note)**follows"), "a <b>(note)</b>follows");
}

// ── 블록 매핑 (SPEC 8절) ────────────────────────────────────────────────

#[test]
fn headings_map_per_channel() {
    assert_eq!(tg("## 제목"), "<b>제목</b>");
    assert_eq!(one("## 제목", Channel::SlackMarkdown), "## 제목");
    assert_eq!(one("## 제목", Channel::Plain), "제목");
}

#[test]
fn heading_levels_do_not_jump() {
    // 두 단계 이상 깊어지면 한 단계로 당긴다.
    assert_eq!(
        one("# 하나\n\n#### 넷", Channel::SlackMarkdown),
        "# 하나\n\n## 넷"
    );
}

#[test]
fn list_markers_are_unified() {
    assert_eq!(one("* 하나\n+ 둘\n- 셋", Channel::SlackMarkdown), "- 하나\n- 둘\n- 셋");
    assert_eq!(tg("* 하나\n+ 둘"), "• 하나\n• 둘");
    assert_eq!(one("3. 셋\n4. 넷", Channel::Plain), "3. 셋\n4. 넷");
}

#[test]
fn quotes_wrap_once_not_per_line() {
    assert_eq!(tg("> 한 줄\n> 두 줄"), "<blockquote>한 줄\n두 줄</blockquote>");
    assert_eq!(one("> 한 줄\n> 두 줄", Channel::Plain), "> 한 줄\n> 두 줄");
}

#[test]
fn fence_info_becomes_a_language_class() {
    assert_eq!(
        tg("```rust\nlet a = 1 < 2;\n```"),
        "<pre><code class=\"language-rust\">let a = 1 &lt; 2;</code></pre>"
    );
}

#[test]
fn links_render_per_channel() {
    let input = "[문서](https://example.com/a?b=1&c=2) 참고";
    assert_eq!(tg(input), "<a href=\"https://example.com/a?b=1&amp;c=2\">문서</a> 참고");
    assert_eq!(one(input, Channel::SlackMarkdown), input);
    assert_eq!(one(input, Channel::Plain), "문서 (https://example.com/a?b=1&c=2) 참고");
}

#[test]
fn html_special_characters_are_escaped() {
    assert_eq!(tg("a < b & c > d"), "a &lt; b &amp; c &gt; d");
}

// ── 정돈 ────────────────────────────────────────────────────────────────

#[test]
fn extra_blank_lines_collapse_to_one() {
    assert_eq!(tg("첫 문단\n\n\n\n\n둘째 문단"), "첫 문단\n\n둘째 문단");
}

#[test]
fn leading_and_trailing_blank_lines_go_away() {
    assert_eq!(tg("\n\n본문\n\n\n"), "본문");
}

// ── CJK 정책 ────────────────────────────────────────────────────────────

/// **한글 옆 마커에 아무것도 끼우지 않는다.** 슬랙 `markdown_text` 는 `**마통**이` 를
/// 그대로 굵게 그리고(실측 2026-09-22), 텔레그램 HTML 은 태그로 나간다 — 목표 채널 어디에도
/// U+200B 가 필요 없다. 끼우면 보이지 않는 글자가 복사에 딸려갈 뿐이다.
#[test]
fn nothing_is_padded_next_to_cjk() {
    let input = "채널**이다** 그리고 **강조**ｱｲｳ 와 `코드`글";
    // 레거시 `mrkdwn` 만 예외다 — 단어 경계에서만 마커를 읽어서 붙은 글자를 U+200B 로 뗀다(아래 `mrkdwn_*`).
    for channel in Channel::all().into_iter().filter(|&c| c != Channel::SlackMrkdwn) {
        let out = render(input, channel).join("");
        assert!(!out.contains('\u{200b}'), "{}: {out:?}", channel.name());
    }
    assert_eq!(one("채널**이다", Channel::SlackMarkdown), "채널**이다**");
    assert_eq!(one("채널**이다", Channel::TelegramHtml), "채널<b>이다</b>");
}

/// **슬랙 `markdown_text` 의 기울임은 `*` 다.** `_기울임_가` 는 슬랙이 글자 그대로 두고
/// `*기울임*가` 는 기울인다(실측 2026-09-22). 패딩 없이 조사를 붙이려면 마커를 바꿔야 한다.
#[test]
fn slack_markdown_text_italic_uses_asterisk() {
    assert_eq!(one("_진료_가 있다", Channel::SlackMarkdown), "*진료*가 있다");
    assert_eq!(one("*진료*가 있다", Channel::SlackMarkdown), "*진료*가 있다");
    assert_eq!(one("~~취소~~가 있다", Channel::SlackMarkdown), "~~취소~~가 있다");
    assert_eq!(one("_진료_가 있다", Channel::TelegramHtml), "<i>진료</i>가 있다");
}

/// **단어 안 `_` 는 `_` 로 연 강조만 닫는다**(검토 중 찾았다, 2026-10-16). `*` 로 연 것까지 닫아서 강조 안의
/// 식별자가 갈렸다 — `*기울임 my_var 끝*` 이 `<i>기울임 my</i>var 끝*` 로, `**굵게 my__var**` 는 밑줄 둘을
/// 잃고 `<b>굵게 my</b>var` 로 나갔다. 보고에는 아무것도 남지 않았다.
#[test]
fn intraword_underscore_closes_only_what_underscore_opened() {
    assert_eq!(one("*기울임 my_var 끝*", Channel::TelegramHtml), "<i>기울임 my_var 끝</i>");
    assert_eq!(one("**굵게 my__var**", Channel::TelegramHtml), "<b>굵게 my__var</b>");
    assert_eq!(one("*a_b_c*", Channel::GithubMarkdown), "*a_b_c*");
    assert_eq!(one("_진료_가 *기울임 snake_case* 끝", Channel::SlackMarkdown), "*진료*가 *기울임 snake_case* 끝");
    // 짝 없는 `*` 뒤에서도 이름이 바뀌지 않는다. 별표는 전처럼 블록 끝에서 닫는다.
    for channel in Channel::all() {
        let out = one("2*3 = 6, snake_case", channel);
        assert!(out.contains("snake_case"), "{}: {out:?}", channel.name());
    }
}

// ── 분할 ────────────────────────────────────────────────────────────────

#[test]
fn parts_stay_within_the_limit_and_keep_markup_whole() {
    let block = "**굵은 문단**이 하나 있고 `코드`도 있다. 이 문단은 길이 한도를 넘기려고 반복된다.\n\n";
    let input = block.repeat(80);
    let parts = render(&input, Channel::TelegramHtml);
    assert!(parts.len() > 1, "한도를 넘겼는데 안 나뉘었다");
    for part in &parts {
        assert!(part.chars().count() <= Channel::TelegramHtml.limit(), "조각이 한도를 넘는다");
        assert!(!part.contains("**"), "마커가 남았다");
        assert_eq!(part.matches("<b>").count(), part.matches("</b>").count(), "태그 짝이 안 맞는다");
        assert_eq!(part.matches("<code>").count(), part.matches("</code>").count());
        assert!(!part.starts_with('\n') && !part.ends_with('\n'), "조각 끝에 빈 줄이 남았다");
    }
}

#[test]
fn a_single_oversized_block_is_cut_with_tags_closed_and_reopened() {
    // 한 블록이 통째로 한도를 넘는 경우. 자르는 자리에서 닫고 다음 조각에서 다시 연다.
    let input = format!("> **{}**", "한글 ".repeat(3000));
    let parts = render(&input, Channel::TelegramHtml);
    assert!(parts.len() > 1);
    for part in &parts {
        assert!(part.chars().count() <= Channel::TelegramHtml.limit());
        assert_eq!(part.matches("<blockquote>").count(), part.matches("</blockquote>").count());
        assert_eq!(part.matches("<b>").count(), part.matches("</b>").count());
    }
}

#[test]
fn a_huge_block_full_of_spans_splits_in_linear_time() {
    // 분할기는 단어마다 열린 스팬을 잰다. 그때마다 블록의 스팬을 처음부터 훑으면 단어 수 × 스팬
    // 수라서, 스팬 10만 개짜리 이 블록 하나에 몇 분이 걸렸다.
    let input = format!("> {}", "**굵게** `코드` 값 ".repeat(50_000));
    for channel in [Channel::SlackMarkdown, Channel::SlackMrkdwn, Channel::GithubMarkdown] {
        let parts = render(&input, channel);
        assert!(parts.len() > 1, "{channel:?}: 한도를 넘겼는데 안 나뉘었다");
        for part in &parts {
            assert!(part.chars().count() <= channel.limit(), "{channel:?}: 조각이 한도를 넘는다");
        }
    }
}

// ── 스트리밍 ────────────────────────────────────────────────────────────

#[test]
fn chunk_boundary_inside_markup_does_not_leak() {
    let mut s = Streamer::new(Channel::TelegramHtml);
    let mut out = String::new();
    out.push_str(s.push("앞말 **굵"));
    // 강조가 아직 안 닫혔다. 여는 태그도 내용도 나가면 안 된다 —
    // 나가 버리면 뒤에 오는 무관한 텍스트를 삼킨다.
    assert_eq!(out, "앞말 ");
    out.push_str(s.push("게** 뒷말"));
    out.push_str(s.finish());
    assert_eq!(out, "앞말 <b>굵게</b> 뒷말");
}

#[test]
fn streaming_never_emits_half_a_tag() {
    let input = "# 제목\n\n**굵게** 있는 문단과 `코드` 그리고\n이어지는 **줄 넘는 강조**다.\n";
    for size in 1..=12 {
        let mut s = Streamer::new(Channel::TelegramHtml);
        let mut seen = String::new();
        for chunk in input.as_bytes().chunks(size) {
            // 바이트로 자르면 UTF-8 이 깨지므로 문자 단위로 다시 맞춘다.
            let _ = chunk;
        }
        let mut buf = String::new();
        for c in input.chars() {
            buf.push(c);
            if buf.chars().count() == size {
                let piece = s.push(&buf);
                assert!(!piece.contains('<') || piece.matches('<').count() == piece.matches('>').count());
                seen.push_str(piece);
                buf.clear();
            }
        }
        seen.push_str(s.push(&buf));
        seen.push_str(s.finish());
        assert_eq!(seen, render(input, Channel::TelegramHtml).join(""));
    }
}

/// **긴 태그도 `>` 까지 붙든다.** 80자에서 놓던 때는 `<div style="…">` 의 `<` 가 글자로 먼저 나가
/// 완성본(태그를 벗긴다)과 갈렸다 — 실제 README 의 HTML 블록에서 나왔다(코퍼스 `html-block-long-tag`).
/// 모르는 태그(`<a …>`)와 맨 앞 `<` 가 먼저인 겹침, 공백 든 오토링크 라벨도 같은 규칙에 걸린다.
#[test]
fn streaming_holds_a_long_tag_until_it_closes() {
    let long = "x".repeat(90);
    let inputs = [
        "<div style=\"background-color: white; padding: 4px; padding-bottom: 8px;\" alt=\"logo\">\n<a href=\"https://x.test/\">링크</a>".to_string(),
        format!("앞 <SPAN class=\"{long}\">글</SPAN> 뒤"),
        format!("Vec<T> 와 <a href=\"https://x.test/{long}\">x</a> 끝"),
        "앞 <span title=\"<b\">글</span> 뒤".to_string(),
        format!("<https://x.test/{long}|라벨 텍스트> 끝"),
        format!("앞 \\<span {long} 뒤"),
        format!("앞 \\\\<span class=\"{long}\">글</span> 뒤"),
    ];
    for input in &inputs {
        for ch in Channel::all() {
            let mut s = Streamer::new(ch);
            let mut seen = String::new();
            for c in input.chars() {
                let mut buf = [0u8; 4];
                seen.push_str(s.push(c.encode_utf8(&mut buf)));
            }
            seen.push_str(s.finish());
            assert_eq!(seen, render(input, ch).join(""), "{} · {input}", ch.name());
        }
    }
}

/// **이스케이프된 `\<` 는 붙들지 않는다.** 인라인 층은 그 `<` 를 글자로 읽으니, `>` 가 없는 긴 줄을
/// 태그 후보로 붙들면 줄 끝까지 아무것도 안 나간다 — 조각마다 흘려야 하는 스트리밍이 멈춘다.
#[test]
fn streaming_does_not_hold_an_escaped_angle() {
    let input = format!("앞 \\<span {} 뒤", "단어 ".repeat(60));
    for ch in Channel::all() {
        let mut s = Streamer::new(ch);
        let mut seen = String::new();
        for c in input.chars() {
            let mut buf = [0u8; 4];
            seen.push_str(s.push(c.encode_utf8(&mut buf)));
        }
        assert!(seen.chars().count() > 100, "{} 줄 끝 전에 흘러야 한다: {seen:?}", ch.name());
        seen.push_str(s.finish());
        assert_eq!(seen, render(&input, ch).join(""), "{}", ch.name());
    }
}

/// **스트리밍 도중 아무 지점에서 끊어도 그 시점의 누적본을 보낼 수 있어야 한다.**
///
/// 인라인은 붙들려서 이미 균형이 맞지만 블록의 여는 마크업은 먼저 나간다.
/// `close_open` 을 덧붙인 결과가 모든 지점에서 균형이 맞는지 본다 — 안 맞으면
/// 그 시점에 보낸 메시지를 채널이 400 으로 거절한다.
#[test]
fn any_mid_stream_snapshot_is_sendable() {
    let input = "# 제목\n\n> 인용 안의 **강조**와\n> 이어지는 줄\n\n```rust\nlet a = 1;\nlet b = 2;\n```\n\n| 열 | 값 |\n|---|---|\n| 가 | 1 |\n\n끝 문단 **굵게**";
    let mut s = Streamer::new(Channel::TelegramHtml);
    let mut acc = String::new();
    let mut checked = 0;
    let mut raw_broken = 0;

    for c in input.chars() {
        let mut piece = [0u8; 4];
        s.push_into(c.encode_utf8(&mut piece), &mut acc);
        if !balanced(&acc) {
            raw_broken += 1;
        }
        let mut snapshot = acc.clone();
        s.close_open(&mut snapshot);
        assert!(balanced(&snapshot), "여기서 끊으면 못 보낸다: {snapshot:?}");
        checked += 1;
    }
    s.finish_into(&mut acc);
    assert!(balanced(&acc));
    assert!(checked > 50, "충분히 많은 지점을 봐야 한다");
    // close_open 없이는 실제로 깨지는 지점이 있어야 한다.
    // 하나도 없으면 이 테스트는 아무것도 지키지 않는 것이다.
    assert!(raw_broken > 0, "누적본이 늘 균형이 맞다면 close_open 은 필요 없는 API 다");
}

/// 태그가 짝이 맞고 순서대로 닫히는가. 채널이 보는 것과 같은 잣대다.
fn balanced(html: &str) -> bool {
    let mut stack: Vec<String> = Vec::new();
    let ch: Vec<char> = html.chars().collect();
    let mut i = 0;
    while i < ch.len() {
        if ch[i] != '<' {
            i += 1;
            continue;
        }
        let closing = ch.get(i + 1) == Some(&'/');
        let from = if closing { i + 2 } else { i + 1 };
        let mut j = from;
        while j < ch.len() && (ch[j].is_ascii_alphanumeric() || ch[j] == '-') {
            j += 1;
        }
        let name: String = ch[from..j].iter().collect();
        while j < ch.len() && ch[j] != '>' {
            j += 1;
        }
        if j >= ch.len() {
            return false; // 태그가 반으로 잘렸다
        }
        if closing {
            if stack.pop().as_deref() != Some(name.as_str()) {
                return false;
            }
        } else {
            stack.push(name);
        }
        i = j + 1;
    }
    stack.is_empty()
}

#[test]
fn empty_input_produces_nothing() {
    assert!(render("", Channel::TelegramHtml).is_empty());
    assert!(render("   \n\n  \n", Channel::TelegramHtml).is_empty());
}

/// **한도보다 긴 주소는 링크로 내지 않는다.**
///
/// `<a href="…">` 하나가 메시지 한 통을 다 차지하면, 조각을 아무리 나눠도 내용이 한
/// 글자도 안 들어간다. 예전에는 여기서 렌더가 끝나지 않았다. 링크를 포기하고 주소를
/// 글로 내보낸다 — 링크는 죽어도 내용은 산다.
#[test]
fn an_address_longer_than_the_limit_becomes_text() {
    let url = format!("https://example.com/{}", "x".repeat(5000));
    let parts = render(&format!("[아주 긴 링크]({url}) 뒤에 오는 글"), Channel::TelegramHtml);

    let joined = parts.join("");
    let preview: String = joined.chars().take(80).collect();
    assert!(!joined.contains("<a "), "링크로 내면 조각이 성립하지 않는다: {preview}");
    assert!(joined.contains("아주 긴 링크"), "링크 텍스트가 사라졌다");
    assert!(joined.contains("뒤에 오는 글"), "뒤쪽 내용이 사라졌다");
    for (i, p) in parts.iter().enumerate() {
        assert!(p.chars().count() <= Channel::TelegramHtml.limit(), "조각 {i} 가 한도를 넘었다");
        assert!(balanced(p), "조각 {i} 의 태그가 안 맞는다");
    }

    // 한도 안쪽 주소는 그대로 링크다.
    let ok = render("[링크](https://example.com/x) 뒤", Channel::TelegramHtml);
    assert!(ok[0].contains("<a href=\"https://example.com/x\">링크</a>"), "{:?}", ok[0]);
}

/// 맨몸 링크는 라벨이 곧 주소다. **escape 차이로 다르다고 보면 주소를 두 번 낸다.**
#[test]
fn an_over_limit_bare_link_is_not_written_twice() {
    let url = format!("https://example.com/?q={}&x=1", "y".repeat(5000));
    let parts = render(&format!("[{url}]({url})"), Channel::TelegramHtml);
    let joined = parts.join("");
    assert_eq!(joined.matches("&amp;x=1").count(), 1, "주소가 두 번 나왔다");
}

/// **짝 없는 백틱 런은 글자다.**
///
/// 코드로 삼켜서 블록 끝까지 닫아 버리면, 뒤에 오던 강조가 통째로 코드 안에 갇힌다.
/// 실제 문서에서 `앞 ``` 뒤에 **굵게**` 의 굵게가 사라지고 있었다.
#[test]
fn an_unpaired_backtick_run_is_text_and_what_follows_still_emphasizes() {
    let got = one("앞부분 ``` 뒤에 **굵게** 가 온다", Channel::TelegramHtml);
    assert_eq!(got, "앞부분 ``` 뒤에 <b>굵게</b> 가 온다");

    // 짝이 맞는 런은 그대로 코드다.
    let got = one("앞 `코드` 와 **굵게**", Channel::TelegramHtml);
    assert_eq!(got, "앞 <code>코드</code> 와 <b>굵게</b>");

    // 긴 런도 짝이 맞으면 코드다.
    let got = one("앞 ``코드 `안` 에`` 와 **굵게**", Channel::TelegramHtml);
    assert_eq!(got, "앞 <code>코드 `안` 에</code> 와 <b>굵게</b>");
}

/// 되돌려 다시 읽을 때 **줄 사이의 구분자도 그대로 있어야 한다.**
///
/// 줄바꿈·인용 접두사·항목 들여쓰기는 블록 층이 출력에 바로 쓴다. 코드 스팬 내용에
/// 같이 안 남겨 두면 되돌릴 때 두 줄이 한 줄로 붙는다.
#[test]
fn replaying_an_unpaired_code_span_keeps_line_breaks() {
    let got = one("앞 `foo\nbar **굵게**", Channel::TelegramHtml);
    assert_eq!(got, "앞 `foo\nbar <b>굵게</b>");

    let got = one("> 인용 `foo\n> bar 뒤", Channel::SlackMarkdown);
    assert_eq!(got, "> 인용 `foo\n> bar 뒤");

    let got = one("- 항목 `foo\n  bar 뒤", Channel::Plain);
    assert_eq!(got, "• 항목 `foo\n  bar 뒤");
}

/// **표에서 넘치는 칸을 버리지 않는다.**
///
/// 칸 안의 `|` 가 칸을 가르면 머리글보다 칸이 많아지는데, GFM 은 넘치는 것을 잘라
/// 낸다. 그러면 저자가 쓴 마지막 칸이 소리 없이 사라진다.
#[test]
fn a_row_with_extra_cells_keeps_them() {
    let input = "| A | B |\n| --- | --- |\n| `x|y` | 뒤쪽 내용 |\n";
    let got = one(input, Channel::Plain);
    assert!(got.contains("뒤쪽 내용"), "넘친 칸이 사라졌다: {got}");

    // 칸 수가 맞는 표는 그대로다.
    let plain = one("| A | B |\n| --- | --- |\n| 하나 | 둘 |\n", Channel::Plain);
    assert!(plain.contains("하나") && plain.contains("둘"), "{plain}");
}

/// **역슬래시 이스케이프.** `\_` 는 밑줄 한 글자지 강조 마커가 아니다.
#[test]
fn a_backslash_escape_makes_the_next_character_plain() {
    assert_eq!(one(r"TEST\_VCLEFT\_FRONT", Channel::TelegramHtml), "TEST_VCLEFT_FRONT");
    assert_eq!(one(r"2 \* 3 과 **굵게**", Channel::TelegramHtml), "2 * 3 과 <b>굵게</b>");
    // 이스케이프된 대괄호는 링크를 열지 않는다.
    assert_eq!(one(r"new createError\[code\](\[msg\])", Channel::Plain), "new createError[code]([msg])");
    // 코드 스팬 안에서는 이스케이프가 없다. 역슬래시도 내용이다.
    assert_eq!(one(r"`코드\_안`", Channel::TelegramHtml), r"<code>코드\_안</code>");
    // 마크다운을 그대로 내보내는 채널은 이스케이프를 지킨다 — 벗기면 뜻이 바뀐다.
    assert_eq!(one(r"2 \* 3", Channel::SlackMarkdown), r"2 \* 3");
}

/// 백틱을 담은 코드 스팬. **울타리를 늘리고 앞뒤 공백 하나를 벗긴다.**
#[test]
fn a_code_span_holding_a_backtick_widens_its_fence() {
    // 마크다운 채널: 백틱 하나로 감싸면 ``` 가 되어 코드 블록으로 읽힌다.
    let got = one("백틱(`` ` ``)으로", Channel::SlackMarkdown);
    assert_eq!(got, "백틱(`` ` ``)으로");

    // HTML 채널: 울타리가 필요 없고 공백만 벗긴다.
    assert_eq!(one("백틱(`` ` ``)으로", Channel::TelegramHtml), "백틱(<code>`</code>)으로");

    // 마커를 지우는 채널은 공백이 곧 낱말 경계라 벗기지 않는다.
    assert_eq!(one("백틱(`` ` ``)으로", Channel::Plain), "백틱( ` )으로");
}

/// 탭만 든 코드 스팬은 바깥 공백을 벗긴다. `trim` 은 탭도 털어서 못 가른다.
#[test]
fn a_tab_only_body_still_loses_its_padding_spaces() {
    assert_eq!(one("가 ` \t ` 나", Channel::TelegramHtml), "가 <code>\t</code> 나");
    // 진짜로 공백뿐이면 그대로 둔다 — 벗길 것이 내용밖에 없다.
    assert_eq!(one("가 `  ` 나", Channel::TelegramHtml), "가 <code>  </code> 나");
}

/// **슬랙 `markdown_text` 는 표를 직접 그린다.** 고정폭으로 내리면 화면에서 코드로 보인다.
/// GFM 그대로 낸다 — 정렬 표시와 셀 안의 마크업, `\|` 까지.
#[test]
fn slack_markdown_text_keeps_tables_as_gfm() {
    let input = "| 항목 | 값 | 비고 |\n|:--|--:|:-:|\n| **마통** | 0원 | a\\|b |\n";
    assert_eq!(
        one(input, Channel::SlackMarkdown),
        "| 항목 | 값 | 비고 |\n| --- | ---: | :---: |\n| **마통** | 0원 | a\\|b |"
    );
    // 못 그리는 채널은 여전히 고정폭이다.
    assert!(one(input, Channel::TelegramHtml).starts_with("<pre>"));
}

/// **`<https://…>` 오토링크.** mrkdwn 습관이 남은 LLM 이 자주 쓴다(한 표본에서 124건).
/// 텔레그램은 `&lt;` 로 이스케이프하면 화면에 꺾쇠가 글자로 보인다 — 링크로 낸다.
#[test]
fn angle_autolink_becomes_a_link() {
    let input = "주소는 <https://a.com/x_y_z?q=1&r=2> 다";
    assert_eq!(
        one(input, Channel::TelegramHtml),
        "주소는 <a href=\"https://a.com/x_y_z?q=1&amp;r=2\">https://a.com/x_y_z?q=1&amp;r=2</a> 다"
    );
    assert_eq!(one(input, Channel::SlackMarkdown), "주소는 <https://a.com/x_y_z?q=1&r=2> 다");
    assert_eq!(one(input, Channel::Plain), "주소는 https://a.com/x_y_z?q=1&r=2 다");
    // 안에 공백이 있으면 링크가 아니다.
    assert_eq!(one("<https://a.com/x y>", Channel::Plain), "<https://a.com/x y>");
    // `<url|텍스트>` — 슬랙 레거시 링크. 슬랙에서 긁어 온 글에 그대로 남는다.
    let legacy = "<https://a.com/p|문서 보기> 참고";
    assert_eq!(one(legacy, Channel::SlackMarkdown), "[문서 보기](https://a.com/p) 참고");
    assert_eq!(one(legacy, Channel::TelegramHtml), "<a href=\"https://a.com/p\">문서 보기</a> 참고");
    assert_eq!(one(legacy, Channel::Plain), "문서 보기 (https://a.com/p) 참고");
}

/// **마크다운에 없는 표현을 메운 HTML 은 태그만 벗긴다.** `<sub>`·`<br>` 이 실측된
/// 것들이다. 텔레그램은 모르는 태그에 400 을 주고, 슬랙 `markdown_text` 도 그리지 않는다.
/// 벗기지 않으면 화면에 `<sub>` 가 글자로 보인다. 모르는 꺾쇠(`Vec<T>`, `1 < 2`)는 글이다.
#[test]
fn known_html_tags_are_stripped_and_unknown_angles_kept() {
    let input = "H<sub>2</sub>O 와 <B>굵</B> Vec<T> 1 < 2 <!-- 주석 --> 끝";
    assert_eq!(one(input, Channel::TelegramHtml), "H2O 와 굵 Vec&lt;T&gt; 1 &lt; 2  끝");
    assert_eq!(one(input, Channel::SlackMarkdown), "H2O 와 굵 Vec<T> 1 < 2  끝");
    // `<br>` 은 줄바꿈이다. 벗겨 버리면 두 줄이 붙는다.
    assert_eq!(one("첫째<br>둘째<br/>셋째", Channel::TelegramHtml), "첫째\n둘째\n셋째");
    // 링크 태그는 벗기지 않는다 — 벗기면 주소가 사라진다.
    assert_eq!(one("<a href=\"u\">t</a>", Channel::SlackMarkdown), "<a href=\"u\">t</a>");
}

/// **GitHub 은 홑 `~` 를 취소선으로, `<T>` 를 태그로 읽는다**(실측 2026-09-30, `POST /markdown`).
/// 글자로 남은 둘은 이스케이프해 낸다 — `약 ~40km, 5~6월` 이 그어지고 `Vec<T>` 의 `T` 가 지워지던
/// 것이다. 코드 안은 이스케이프가 글자로 보이니 그대로 두고, 진짜 취소선 `~~` 도 그대로다.
#[test]
fn github_escapes_tilde_and_angle_outside_code() {
    let g = |s| one(s, Channel::GithubMarkdown);
    assert_eq!(g("약 ~40km, 5~6월 이동"), r"약 \~40km, 5\~6월 이동");
    assert_eq!(g("Vec<T> 와 1 < 2"), r"Vec\<T> 와 1 \< 2");
    assert_eq!(g("~~취소~~가 `a~b <T>`"), "~~취소~~가 `a~b <T>`");
    assert_eq!(g("```\nx ~ <y>\n```"), "```\nx ~ <y>\n```");
    // 저자가 이스케이프해 둔 것은 한 번만 이스케이프한다.
    assert_eq!(g(r"5\~6월 \<T>"), r"5\~6월 \<T>");
    // `$…$` 를 수식으로 적는 채널이라 저자의 `\$` 도 지킨다(노션과 같다).
    assert_eq!(g(r"가격은 \$5-\$10"), r"가격은 \$5-\$10");
    // 표 칸도 본문이다.
    assert_eq!(g("| a~b |\n|---|\n| <T> |"), "| a\\~b |\n| --- |\n| \\<T> |");
    // 오토링크·링크 주소는 건드리지 않는다.
    assert_eq!(g("<https://a.com/~me>"), "<https://a.com/~me>");
    // 헤딩은 여섯 단계를 다 그린다.
    assert_eq!(g("# 하나\n\n## 둘\n\n### 셋\n\n#### 넷"), "# 하나\n\n## 둘\n\n### 셋\n\n#### 넷");
}

/// **옵시디언에서도 물결이 깨진다**(제보 2026-10-16). GitHub 에서 잰 고장(홑 `~` 둘 사이가 그어진다)과
/// 같은 것으로 보고 GitHub 의 규칙으로 낸다. 노트는 메시지가 아니라 파일이라 나누지 않고, 호출자가 한도를
/// 주면 그때만 나눈다.
#[test]
fn obsidian_escapes_tilde_like_github_and_does_not_split() {
    let o = |s| one(s, Channel::ObsidianMarkdown);
    assert_eq!(o("**1~3단계**는 필수이고 반품은 5~7일 걸린다"), r"**1\~3단계**는 필수이고 반품은 5\~7일 걸린다");
    assert_eq!(o("약 ~40km, 5~6월 이동"), r"약 \~40km, 5\~6월 이동");
    assert_eq!(o("~~취소~~가 `a~b <T>`"), "~~취소~~가 `a~b <T>`");
    for input in ["Vec<T> 와 1 < 2", "**설정(config)**을 바꾼다", "<sub>모델 · 토큰</sub> 꼬리말", "| a~b |\n|---|\n| <T> |"] {
        assert_eq!(o(input), one(input, Channel::GithubMarkdown), "{input}");
    }
    // 위키링크 안은 노트·첨부의 이름이라 손대지 않는다 — 밖의 `~` 만 이스케이프한다. GitHub 은 위키링크를
    // 모르니 전처럼 안까지 이스케이프한다.
    assert_eq!(o("[[5~6월 계획]] 은 7~8월로"), r"[[5~6월 계획]] 은 7\~8월로");
    assert_eq!(o("![[도식 1~2.png]] [[노트#5~6월|일정]]"), "![[도식 1~2.png]] [[노트#5~6월|일정]]");
    assert_eq!(one("[[5~6월 계획]]", Channel::GithubMarkdown), r"[[5\~6월 계획]]");
    // 비었거나 안 닫힌 `[[` 는 위키링크가 아니다.
    assert_eq!(o("[[]] 와 [[5~6"), r"[[]] 와 [[5\~6");
    // 스트리밍도 같다 — `[` 는 짝이 정해질 때까지 블록 층이 붙들어서 위키링크가 한 번에 들어온다.
    for input in ["[[5~6월 계획]] 은 7~8월로", "![[도식 1~2.png]] [[노트#5~6월|일정]]", "[[]] 와 [[5~6"] {
        let chars: Vec<char> = input.chars().collect();
        for size in 1..=chars.len() {
            let mut s = Streamer::new(Channel::ObsidianMarkdown);
            let mut got = String::new();
            for chunk in chars.chunks(size) {
                s.push_into(&chunk.iter().collect::<String>(), &mut got);
            }
            s.finish_into(&mut got);
            assert_eq!(got, o(input), "{input:?} · 조각 {size}");
        }
    }
    let long = "가나다 ".repeat(30_000);
    assert_eq!(render(&long, Channel::ObsidianMarkdown).len(), 1);
    let opts = mdwire::Options { limit: Some(4096), ..Default::default() };
    let parts = mdwire::render_with(&long, Channel::ObsidianMarkdown, opts).parts;
    assert!(parts.len() > 1 && parts.iter().all(|p| p.chars().count() <= 4096));
}

/// **레거시 `mrkdwn` 은 마커가 다르고 글자를 엔티티로 쓴다**(슬랙 문서, 슬랙에서 재지는 않았다). 헤딩과 표
/// 구문이 없어 텔레그램처럼 굵은 줄과 고정폭 블록으로 낸다.
#[test]
fn mrkdwn_writes_legacy_markers_and_entities() {
    let m = |s| one(s, Channel::SlackMrkdwn);
    assert_eq!(m("**굵게** 와 *기울임* 과 ~~취소~~ 와 `코드`"), "*굵게* 와 _기울임_ 과 ~취소~ 와 `코드`");
    assert_eq!(m("***둘 다***"), "*_둘 다_*");
    assert_eq!(m("a & b < c > d `x<y&z`"), "a &amp; b &lt; c &gt; d `x&lt;y&amp;z`");
    assert_eq!(m("```rust\nlet x = a && b;\n```"), "```\nlet x = a &amp;&amp; b;\n```");
    // 이스케이프가 없어서 백틱은 다르게 쓴다. 코드 스팬 안은 U+02CB, 글자로 남은 런은 U+200B 로 뗀다 — 둘 다
    // 그대로 두면 `` ``` `` 가 코드 블록을 연다.
    assert_eq!(m("`` a`b ``"), "`a\u{2cb}b`");
    assert_eq!(m("짝 없는 ``` 런"), "짝 없는 `\u{200b}`\u{200b}` 런");
    assert_eq!(m("````\n```\n````"), "```\n`\u{200b}`\u{200b}`\n```");
    assert_eq!(m("## 배포 **목록**\n\n- 하나\n\n---"), "*배포 목록*\n\n• 하나\n\n──────────");
    assert_eq!(m("> 인용 **굵게**"), "> 인용 *굵게*");
    assert_eq!(m("| 이름 | 값 |\n|---|---|\n| 가 | 1 |"), "```\n이름 | 값\n---- | --\n가   | 1\n```");
    // 이스케이프가 없어서 글자 `*` `_` `~` 는 여는 마커가 될 자리에서 닮은 글자로 쓴다. 앞이 글자이거나 뒤가
    // 공백이면 열지 못하니 둔다.
    assert_eq!(m("~예전 경로~ 와 5~6월, \\*별\\* 와 2 * 3"), "\u{223c}예전 경로~ 와 5~6월, \u{2217}별* 와 2 * 3");
    assert_eq!(mdwire::render_with("~예전~ 2 * 3", Channel::SlackMrkdwn, Default::default()).repairs.escaped_char, 1);
    // 홑 `*` 는 표준대로 기울임으로 읽는다(`SPEC.md` 5.1) — 레거시로 쓴 답을 그대로 넣으면 기울임이 된다.
    assert_eq!(m("*굵게 의도*"), "_굵게 의도_");
}

/// `<주소|글>` 로 쓴다. 주소의 `|` 는 글과 주소를 가르는 자리라 퍼센트로, `&` 는 엔티티로 쓴다. 스킴이 없는
/// 주소는 슬랙이 링크로 못 만들어 글과 주소를 둔다. 이미지는 구문이 없어 링크다.
#[test]
fn mrkdwn_links_are_angle_bracketed() {
    let m = |s| one(s, Channel::SlackMrkdwn);
    assert_eq!(m("[문서](https://a.test/x?a=1&b=2)"), "<https://a.test/x?a=1&amp;b=2|문서>");
    assert_eq!(m("<https://a.test> 와 [https://b.test](https://b.test)"), "<https://a.test> 와 <https://b.test>");
    assert_eq!(m("[파이프](https://a.test/a|b)"), "<https://a.test/a%7Cb|파이프>");
    assert_eq!(m("[상대](./a.md)"), "상대 (./a.md)");
    assert_eq!(m("![그림](https://a.test/x.png)"), "<https://a.test/x.png|그림>");
    assert_eq!(m("<https://a.test|레거시>"), "<https://a.test|레거시>");
}

/// **마커에 붙은 글자는 U+200B 로 뗀다.** `mrkdwn` 은 단어 경계에서만 마커를 읽어서 조사가 붙은
/// `*마통*이` 를 강조로 못 잡는다는 관측이 있었다(`DESIGN.md` 3절). 공백·구두점 옆에는 끼우지 않는다.
#[test]
fn mrkdwn_separates_markers_from_glued_letters() {
    let m = |s| one(s, Channel::SlackMrkdwn);
    assert_eq!(m("**마통**이 0이고 `git`로 *진료*가"), "*마통*\u{200b}이 0이고 `git`\u{200b}로 _진료_\u{200b}가");
    assert_eq!(m("값**굵게**다"), "값\u{200b}*굵게*\u{200b}다");
    assert_eq!(m("(**괄호**) 와 **공백** 옆"), "(*괄호*) 와 *공백* 옆");
    assert_eq!(mdwire::render_with("**마통**이", Channel::SlackMrkdwn, Default::default()).repairs.tag_emphasis, 1);
    // 출력에서 붙는 이웃도 뗀다 — 벗긴 태그 너머의 글자와, 같은 마커로 바뀐 앞 강조의 닫는 마커(리뷰에서 재현).
    assert_eq!(m("**굵게**<span>뒤</span>"), "*굵게*\u{200b}뒤");
    assert_eq!(m("앞<span>**굵게**</span>"), "앞\u{200b}*굵게*\u{200b}");
    assert_eq!(m("**a**__b__ 와 *a*_b_"), "*a*\u{200b}*b* 와 _a_\u{200b}_b_");
    assert_eq!(m("_**둘 다**_"), "_*둘 다*_");
}

/// **한도를 넘는 링크 글은 조각마다 `>` 로 닫고 `<주소|` 로 다시 연다**(리뷰에서 재현). 분할기가 링크를 모르면
/// 앞 조각이 `<주소|글` 로 끝나고 `>` 가 다음 조각에 간다.
#[test]
fn mrkdwn_links_survive_splits() {
    for label in ["x".repeat(3100), "가나 ".repeat(1100)] {
        let parts = render(&format!("**[{label}](https://a.test/a_b)** 끝"), Channel::SlackMrkdwn);
        assert!(parts.len() > 1);
        for p in &parts {
            assert!(p.chars().count() <= 3000);
            assert!(p.starts_with("*<https://a.test/a_b|"), "{:?}", &p[..40]);
            assert_eq!(p.matches('<').count(), p.matches('>').count(), "{p:?}");
        }
    }
}

/// 글자로 쓴 마커는 마커로 읽힐 자리에서만 닮은 글자로 바꾼다 — 여는 자리(앞이 글자가 아니고 뒤가 공백이
/// 아님)와, 같은 마커로 그린 강조 안의 닫는 자리. 런은 글자마다 본다. 되돌린 마커도 같은 규칙이다.
#[test]
fn mrkdwn_guards_literal_markers_where_they_would_read() {
    let m = |s| one(s, Channel::SlackMrkdwn);
    assert_eq!(m("SELECT * FROM t"), "SELECT * FROM t");
    assert_eq!(m("**굵게 5* 끝**"), "*굵게 5\u{2217} 끝*");
    assert_eq!(m("~~약 5~ 10분~~"), "~약 5\u{223c} 10분~");
    assert_eq!(m("MY__VAR 값"), "MY_\u{ff3f}VAR 값");
    assert_eq!(m("snake__case__x"), "snake_\u{ff3f}case_\u{ff3f}x");
    assert_eq!(m("x**(y)**z"), "x*\u{2217}(y)\u{2217}\u{2217}z");
    // 텍스트로 떨어진 링크의 주소도 본문이다.
    assert_eq!(m("[초안](./_draft_.md)"), "초안 (./\u{ff3f}draft\u{ff3f}.md)");
    // 줄 첫머리의 `\>` 는 인용이 아니다 — 슬랙은 인용을 `&gt;` 로 적는다.
    assert_eq!(m("\\> 인용 아님\n\\> 둘째"), "\u{200b}&gt; 인용 아님\n\u{200b}&gt; 둘째");
    assert_eq!(m("a \\> b"), "a &gt; b");
}

/// 굵은 자리 안의 굵게는 버린다 — 링크 라벨 안이어도. 코드 스팬도 글자에 붙으면 U+200B 로 뗀다.
#[test]
fn mrkdwn_drops_nested_bold_in_labels_and_separates_code_spans() {
    let m = |s| one(s, Channel::SlackMrkdwn);
    assert_eq!(m("## 제목 [**링크**](https://x.test)"), "*제목 <https://x.test|링크>*");
    assert_eq!(m("**굵게 [**링크**](https://x.test) 끝**"), "*굵게 <https://x.test|링크> 끝*");
    assert_eq!(m("[**링크**](https://x.test)"), "<https://x.test|*링크*>");
    assert_eq!(m("`git`b"), "`git`\u{200b}b");
    assert_eq!(m("`git`로 와 *x*"), "`git`\u{200b}로 와 _x_");
    assert_eq!(m("**a**b `c` d"), "*a*\u{200b}b `c` d");
}

/// **나눌 때 렌더러가 글자로 둔 기호와는 짝을 맺지 않는다.** `snake_case` 의 `_` 나 `5~6월` 의 `~` 를 마커로
/// 짝지으면 나눈 자리에 없던 `_` `~` 가 닫히고 다시 열린다. 짝은 줄을 넘지 않는다.
#[test]
fn mrkdwn_splits_do_not_pair_literal_markers() {
    let filler = "가나다라마바사아 ".repeat(400);
    for (input, c) in [
        (format!("변수 snake_case 를 본다 {filler}그리고 other_var 끝"), '_'),
        (format!("약 5~6월 경로 {filler}그 경로~ 끝"), '~'),
        (format!("_줄 하나_\n{filler}끝_"), '_'),
    ] {
        let parts = render(&input, Channel::SlackMrkdwn);
        assert!(parts.len() > 1);
        assert_eq!(parts.iter().map(|p| p.matches(c).count()).sum::<usize>(), input.matches(c).count(), "{input:.40}");
    }
}

/// **강조는 줄마다 닫는다.** 줄을 넘는 짝을 `mrkdwn` 이 그리는지 재지 않았는데, 줄마다 닫은 모양은 어느
/// 쪽이든 같은 범위로 그려진다. 코퍼스 `mrkdwn-bold-across-linebreak` 가 이 채널이 막으려는 고장이다.
#[test]
fn mrkdwn_closes_emphasis_on_every_line() {
    let m = |s| one(s, Channel::SlackMrkdwn);
    assert_eq!(m("**첫 줄에서 열고\n둘째 줄에서 닫힘**입니다."), "*첫 줄에서 열고*\n*둘째 줄에서 닫힘*\u{200b}입니다.");
}

/// 한도는 `section` 텍스트의 3,000자다. 나눈 자리에서 열린 마커는 닫고 다음 조각에서 다시 연다 — 홑마커도
/// 짝으로 본다. 스트리밍은 완성본과 같다.
#[test]
fn mrkdwn_splits_at_section_limit_and_streams_the_same() {
    assert_eq!(Channel::SlackMrkdwn.limit(), 3000);
    let long = format!("**{}가나다**이다", "가나다 ".repeat(1500));
    let parts = render(&long, Channel::SlackMrkdwn);
    assert!(parts.len() > 1);
    for p in &parts {
        assert!(p.chars().count() <= 3000);
        assert!(p.starts_with('*'), "{p:?}");
    }
    assert!(parts[..parts.len() - 1].iter().all(|p| p.ends_with('*')));
    for input in [
        "**마통**이 [문서](https://a.test?a=1&b=2) 와 `a<b`\n\n## 제목 **굵게**",
        "~~a~~ ***b*** _c_",
        "**굵게 5* 끝** 와 SELECT * FROM t 와 MY__VAR",
        "`git`b 와 \\> x\n\\> y 와 ## [**링크**](https://x.test) [초안](./_d_.md)",
    ] {
        let chars: Vec<char> = input.chars().collect();
        for size in 1..=chars.len() {
            let mut s = Streamer::new(Channel::SlackMrkdwn);
            let mut got = String::new();
            for chunk in chars.chunks(size) {
                s.push_into(&chunk.iter().collect::<String>(), &mut got);
            }
            s.finish_into(&mut got);
            assert_eq!(got, one(input, Channel::SlackMrkdwn), "{input:?} · 조각 {size}");
        }
    }
}

/// **노션은 GitHub 과 같은 마크다운에서 출발하되 반대로 가는 곳이 있다**(실측 2026-10-01, 커넥터로
/// 페이지를 만들고 되읽었다). 조사 앞 강조는 노션이 그대로 그려 `<strong>` 으로 바꾸지 않고, 인라인
/// HTML 은 글자로 보여서 벗긴다. 마스킹 번호의 `*` 와 홀로 쓴 `\` 는 노션이 먹어서 이스케이프하고,
/// `~`·`<` 는 글자로 그려 둔다. `<url>` 은 꺾쇠가 글자로 남아 링크 문법으로 쓴다.
#[test]
fn notion_escapes_what_it_eats_and_strips_tags() {
    let n = |s| one(s, Channel::NotionMarkdown);
    assert_eq!(n("**설정(config)**을 바꾼다"), "**설정(config)**을 바꾼다");
    assert_eq!(n("H<sub>2</sub>O 와 <kbd>C</kbd>"), "H2O 와 C");
    assert_eq!(n("카드 1***-****-001* 끝"), r"카드 1\*\*\*-\*\*\*\*-001\* 끝");
    assert_eq!(n(r"백슬래시 \ 하나"), r"백슬래시 \\ 하나");
    assert_eq!(n("약 ~40km, Vec<T>"), "약 ~40km, Vec<T>");
    // 저자가 이스케이프해 둔 것은 한 번만, 코드 안은 그대로.
    assert_eq!(n(r"\*별\* `a*b\c`"), r"\*별\* `a*b\c`");
    assert_eq!(n("<https://a.com/x_y>"), r"[https://a.com/x\_y](https://a.com/x_y)");
    assert_eq!(n("##### 다섯\n\n* 별표 목록"), "#### 다섯\n\n- 별표 목록");
    // 자체 리뷰에서 나온 것들 — 노션에 다시 올려 재 봤다.
    // `<br>` 은 그린다(칸 안에서도) — `\n` 으로 바꾸면 인용이 갈린다.
    assert_eq!(n("> **a<br>b** 끝"), "> **a<br>b** 끝");
    assert_eq!(
        n("| a |\n|---|\n| 줄<br>바꿈 |"),
        "<table header-row=\"true\">\n<tr>\n<td>a</td>\n</tr>\n<tr>\n<td>줄<br>바꿈</td>\n</tr>\n</table>"
    );
    // 줄 끝 역슬래시는 글자로 둔다(이스케이프한다) — 노션에 하드 브레이크 문법이 없고, 지우면 문단 끝의
    // `C:\` 같은 글자까지 사라진다.
    assert_eq!(n("foo\\\nbar"), "foo\\\\\nbar");
    assert_eq!(n(r"path C:\"), r"path C:\\");
    // `\$` 는 지킨다 — 벗기면 `$x$` 가 수식이 된다.
    assert_eq!(n(r"\$x\$ 와 $5"), r"\$x\$ 와 $5");
    // 오토링크 라벨의 마커 글자는 이스케이프하고, 주소의 괄호는 퍼센트로.
    assert_eq!(n("<https://a.com/*x*>"), r"[https://a.com/\*x\*](https://a.com/*x*)");
    assert_eq!(n("<https://a.com/x)>"), "[https://a.com/x)](https://a.com/x%29)");
}

/// **노션은 줄을 넘는 강조의 짝을 못 맞춘다**(실측 2026-10-01) — `**줄을\n넘는 굵게**` 는 `**` 가
/// 비쳤고, 인용·목록 안에서는 굵게가 통째로 사라졌다. 줄마다 닫고, 다음 줄은 접두사 뒤에서 다시 연다.
#[test]
fn notion_closes_emphasis_at_each_line() {
    let n = |s| one(s, Channel::NotionMarkdown);
    assert_eq!(n("**줄을\n넘는 굵게**와 끝"), "**줄을**\n**넘는 굵게**와 끝");
    assert_eq!(n("> **인용\n> 안의** 굵게"), "> **인용**\n> **안의** 굵게");
    assert_eq!(n("- **항목\n  이어짐** 끝\n- 둘"), "- **항목**\n  **이어짐** 끝\n- 둘");
    assert_eq!(n("*기울임 **굵게\n이어짐** 끝*"), "*기울임 **굵게***\n***이어짐** 끝*");
    assert_eq!(n("`코드\n이어짐`"), "`코드`\n`이어짐`");
    // 백틱이 든 코드 스팬도 줄마다 — 울타리는 그 줄의 가장 긴 런보다 하나 길게.
    assert_eq!(n("`a``\nb`"), "``` a`` ```\n`b`");
    // 줄 끝 공백은 닫는 마커 밖으로 — 공백 뒤의 `**` 는 닫기가 아니다.
    assert_eq!(n("**끝 \n다음**"), "**끝**\n**다음**");
    // 줄을 넘는 링크는 노션도 링크로 읽지 않는다(대괄호가 글자로 남는다, 실측) — 줄마다 감싸야
    // 굵게라도 산다. 안 감싸면 굵게가 통째로 사라졌다.
    assert_eq!(n("**[링크\n이어](http://x.com)**"), "**[링크**\n**이어](http://x.com)**");
    // 다른 채널은 그대로다.
    assert_eq!(one("**줄을\n넘는**", Channel::GithubMarkdown), "**줄을\n넘는**");
}

/// **노션에는 표를 `<table>` 로 낸다**(실측 2026-10-01). 파이프 표로 내면 칸 안의 `|` 가 — 코드
/// 스팬 안이든 `\|` 로 이스케이프했든 — 칸을 갈라 뒤의 내용이 사라졌다. `<table>` 에서는 글자다.
#[test]
fn notion_writes_tables_as_xml() {
    let out = one("| 항목 | 비고 |\n|:--|--:|\n| **마통** | a \\| b |", Channel::NotionMarkdown);
    assert_eq!(
        out,
        "<table header-row=\"true\">\n<tr>\n<td>항목</td>\n<td>비고</td>\n</tr>\n<tr>\n<td>**마통**</td>\n<td>a | b</td>\n</tr>\n</table>"
    );
}

/// **한도를 넘는 노션 표는 머리글을 되풀이한 표 여럿으로 나눈다.** 분할기는 태그를 모르고 줄로
/// 끊어서, 한 표를 가르면 앞 조각은 `</table>` 없이 끝나고 뒤 조각은 `<tr>` 로 시작했다.
#[test]
fn notion_splits_long_tables_into_whole_tables() {
    let mut input = String::from("| a | b |\n|---|---|\n");
    for i in 0..40 {
        input.push_str(&format!("| 행{i} | 값{i} 가나다라 |\n"));
    }
    let opts = mdwire::Options { limit: Some(300), ..Default::default() };
    let parts = mdwire::render_with(&input, Channel::NotionMarkdown, opts).parts;
    assert!(parts.len() > 1);
    for p in &parts {
        assert!(p.chars().count() <= 300, "{p}");
        assert!(p.starts_with("<table header-row=\"true\">\n<tr>\n<td>a</td>") && p.ends_with("</table>"), "{p}");
    }
    // 머리글과 함께 한도에 안 드는 행은 표 밖의 글로 내린다 — 표는 조각마다 온전하다.
    let long = format!("| 머리 | 둘 |\n|---|---|\n| 짧음 | 가 |\n| {} | 나 |\n| 짧음2 | 다 |", "긴칸".repeat(200));
    let opts = mdwire::Options { limit: Some(300), ..Default::default() };
    let parts = mdwire::render_with(&long, Channel::NotionMarkdown, opts).parts;
    for p in &parts {
        assert!(p.chars().count() <= 300);
        assert_eq!(p.matches("<table ").count(), p.matches("</table>").count(), "{p}");
    }
    assert!(parts.concat().contains("긴칸긴칸 | 나"));
    // 칸에 글자로 적힌 태그 모양은 이스케이프한다 — `</td>` 가 칸을 닫았다.
    assert_eq!(
        one("| a |\n|---|\n| x </td> y <br> z |", Channel::NotionMarkdown),
        "<table header-row=\"true\">\n<tr>\n<td>a</td>\n</tr>\n<tr>\n<td>x \\<\\/td\\> y <br> z</td>\n</tr>\n</table>"
    );
    // 두 번째 자체 리뷰: 닫히지 않는 꺾쇠(`i<n`)는 태그가 아니라 뒤의 `<br>` 을 건드리지 않고, 코드
    // 안의 `<T>` 는 그대로(코드 안의 이스케이프는 글자로 보인다) — 칸을 깨는 `</td>` 만 막는다.
    let cells = one("| a | b |\n|---|---|\n| i<n 일 때<br>반복 | `Option<T>` 와 `x</td>y` |", Channel::NotionMarkdown);
    assert!(cells.contains("<td>i<n 일 때<br>반복</td>"), "{cells}");
    assert!(cells.contains(r"<td>`Option<T>` 와 `x\<\/td\>y`</td>"), "{cells}");
    // 행이 전부 글로 내려가도 머리글은 남고, 글로 내린 줄의 첫머리는 이스케이프한다.
    let only = format!("| 이름 | 설명 |\n|---|---|\n| # 제목처럼 | {} |", "가 ".repeat(200));
    let opts = mdwire::Options { limit: Some(256), ..Default::default() };
    let out = mdwire::render_with(&only, Channel::NotionMarkdown, opts).parts.concat();
    assert!(out.starts_with("이름 | 설명\n\\# 제목처럼 | 가 가"), "{out}");
    // 스트리밍은 채널 한도(65,536)로 재므로 이 크기는 표 하나다.
    let mut s = mdwire::Streamer::new(Channel::NotionMarkdown);
    let mut acc = String::new();
    s.push_into(&input, &mut acc);
    s.finish_into(&mut acc);
    assert_eq!(acc.matches("<table ").count(), 1);
}

/// **보고는 채널에 맞춰 바꾼 것도 센다**(실사용 보고 — GitHub 코멘트 44개 중 22개의 출력이 달라졌는데
/// 보고는 1건이었다). 붙이기 전에 무엇이 바뀌는지 보는 데 쓴다.
#[test]
fn report_counts_what_the_channel_rewrote() {
    let r = |s: &str, ch| mdwire::render_with(s, ch, mdwire::Options::default()).repairs;
    let gh = r(
        "약 ~40km, **「설정」**가 <!-- x --> H<sub>2</sub>\n\n* 하나\n- 둘\n\n| a |\n|---|\n| 1 |\n\n| b |\n| --- |\n| 2 |",
        Channel::GithubMarkdown,
    );
    assert_eq!(
        (gh.escaped_char, gh.tag_emphasis, gh.stripped_html, gh.rewritten_bullet, gh.rewritten_table, gh.converted_marker),
        (1, 1, 1, 1, 1, 0),
        "{gh:?}"
    );
    let slack = r("_기울임_ __굵게__ <https://a.com|링크>\n• 항목", Channel::SlackMarkdown);
    assert_eq!((slack.converted_marker, slack.rewritten_bullet), (3, 1), "{slack:?}");
    // 바꿀 것이 없으면 0 이다 — 이미 채널의 모양인 글.
    assert!(!r("**굵게** 와 `코드`\n\n- 하나", Channel::SlackMarkdown).changed());
    // `any()` 는 고친 것만 본다 — 이스케이프 하나로 "모델이 서식을 깼다"가 되지 않는다.
    let tilde = r("약 ~40km", Channel::GithubMarkdown);
    assert!(tilde.changed() && !tilde.any(), "{tilde:?}");
    // 옵시디언도 GitHub 과 같이 센다. 손대지 않은 위키링크 안은 세지 않는다.
    assert_eq!(r("약 ~40km, 5~6월", Channel::ObsidianMarkdown).escaped_char, 2);
    assert_eq!(r("[[5~6월]] 7~8월", Channel::ObsidianMarkdown).escaped_char, 1);
    // 줄 첫머리에서 벗긴 태그는 한 번씩 센다(두 번 세던 것).
    assert_eq!(r("<br>\n**x**", Channel::GithubMarkdown).stripped_html, 1);
    // `<url|텍스트>` 라벨의 이스케이프도 센다.
    assert_eq!(r("<https://a.com|l~x>", Channel::GithubMarkdown).escaped_char, 1);
    // 번호 목록 기호를 다시 쓴 것도 센다(`1)` → `1.`).
    assert_eq!(r("1) a\n2) b", Channel::SlackMarkdown).rewritten_bullet, 2);
}

/// **슬랙은 글자 `*` 를 `\*` 로 낸다**(실측 2026-10-02). 글자로 둔 별표를 슬랙이 CommonMark 로 다시 읽어
/// `**z 와 2**` 와 마스킹 번호의 `-****-` 를 굵게로 그렸다. `\*` 는 글자로 그린다.
#[test]
fn slack_escapes_literal_asterisks() {
    let s = |x| one(x, Channel::SlackMarkdown);
    assert_eq!(s("x**(y)**z 와 2**(n-1)**2"), "x\\*\\*(y)\\*\\*z 와 2\\*\\*(n-1)\\*\\*2");
    assert_eq!(s("카드 4***-****-003* 번호"), "카드 4\\*\\*\\*-\\*\\*\\*\\*-003\\* 번호");
    assert_eq!(s("underfront.* (4개), 2 ** 3"), "underfront.\\* (4개), 2 \\*\\* 3");
    // 마커는 그대로다 — 이스케이프는 글자로 판정된 별표에만.
    assert_eq!(s("**굵게** 와 *기울임*"), "**굵게** 와 *기울임*");
    let r = mdwire::render_with("2 ** 3", Channel::SlackMarkdown, mdwire::Options::default()).repairs;
    assert_eq!(r.escaped_char, 2, "{r:?}");
}

/// **여는 쪽이 막힌 강조는 같은 줄의 거울 모양 마커와 짝짓는다**(`값**(합계)**를`). 짝이 없으면 버리지 않고
/// 글자로 되돌린다 — `2**(n-1)` 의 `**` 는 거듭제곱이다. 글롭 · 마스킹 번호 · 줄을 넘는 것은 그대로다.
#[test]
fn hemmed_opener_pairs_with_its_mirror_on_the_same_line() {
    let t = |s| one(s, Channel::TelegramHtml);
    assert_eq!(t("값**(합계)**를 본다"), "값<b>(합계)</b>를 본다");
    assert_eq!(t("이름이**\"홍길동\"**이다"), "이름이<b>\"홍길동\"</b>이다");
    assert_eq!(one("값**(합계)**를", Channel::GithubMarkdown), "값<strong>(합계)</strong>를");
    assert_eq!(one("값**(합계)**를", Channel::SlackMarkdown), "값**\u{2060}(합계)\u{2060}**를");
    assert_eq!(t("2**(n-1) 은 거듭제곱"), "2**(n-1) 은 거듭제곱");
    // 양 끝이 다 ASCII 영숫자면 수식이다 — 짝짓지 않고 글자로 둔다.
    assert_eq!(t("x**(y)**z 와 2**(n-1)**2"), "x**(y)**z 와 2**(n-1)**2");
    assert_eq!(t("a**(b)**를 본다"), "a<b>(b)</b>를 본다");
    // 막힌 여는 마커가 또 오면 앞의 것은 글자로 — 앞의 것이 뒤의 거울 짝을 가로채면 안 된다.
    assert_eq!(t("x**(y)**z 와 값**(합계)**를"), "x**(y)**z 와 값<b>(합계)</b>를");
    // 거울 짝은 뒤에 글자(조사)가 와야 한다 — 마스킹 번호의 홑 `*` 가 같은 줄 멀리의 글롭과 묶이면 안 된다.
    assert_eq!(t("카드 4***-****-****-003* 번호, underfront.* (4개)"), "카드 4***-****-****-003* 번호, underfront.* (4개)");
    assert_eq!(t("값**(합계)**."), "값**(합계)**.");
    assert_eq!(t("underfront.* (4개), minjunkim.* (3개)"), "underfront.* (4개), minjunkim.* (3개)");
    assert_eq!(t("마스킹 4***-****-****-003* 번호"), "마스킹 4***-****-****-003* 번호");
    assert_eq!(t("값**(합계)\n**다음** 줄"), "값**(합계)\n<b>다음</b> 줄");
    // 앞이 여는 괄호인 마커는 거울이 아니라 다음 강조의 여는 마커다 — 막힌 마커는 글자로 돌아간다.
    assert_eq!(t("2**(n-1) (**주의**)"), "2**(n-1) (<b>주의</b>)");
    assert_eq!(t("2**(n-1) 【**주의**】"), "2**(n-1) 【<b>주의</b>】");
    // 안 닫힌 코드 스팬을 되돌려 다시 읽을 때도 줄은 줄이다 — 줄을 넘은 거울과 짝짓지 않고,
    // 같은 줄에 있던 거울과는 짝짓는다.
    assert_eq!(t("`값**(합계)\n)**를 끝"), "`값**(합계)\n)**를 끝");
    assert_eq!(t("값**(합계) `x )**를\ny"), "값<b>(합계) `x )</b>를\ny");
    // 추측으로 짝지은 것은 보고에서 센다 — 고친 것(`any`)에 든다.
    let r = mdwire::render_with("값**(합계)**를 · 2**(n-1)", Channel::TelegramHtml, mdwire::Options::default()).repairs;
    assert_eq!((r.guessed_pair, r.dropped_marker), (1, 0), "{r:?}");
    assert!(r.any());
}

/// **GFM 이 마커를 못 읽는 자리의 강조는 태그로 낸다**(실측 2026-09-30). 닫는 `**` 앞이
/// 구두점이고 뒤에 조사가 붙으면 GFM 은 닫지 않아 별표가 글자로 남고, 여럿이면 범위가 뒤집힌다.
#[test]
fn github_uses_tags_where_gfm_cannot_pair_markers() {
    let g = |s| one(s, Channel::GithubMarkdown);
    assert_eq!(g("**설정(config)**을 바꾼다"), "<strong>설정(config)</strong>을 바꾼다");
    assert_eq!(g("*\"인용\"*은 · ~~(취소)~~가"), "<em>\"인용\"</em>은 · <del>(취소)</del>가");
    assert_eq!(g("**`코드`**였다"), "<strong>`코드`</strong>였다");
    // GFM 이 읽는 자리는 마커 그대로다 — 원문을 되도록 그대로 둔다.
    assert_eq!(g("**마통**이 · **(중요)** 다 · 앞 **\"인용\"** 뒤"), "**마통**이 · **(중요)** 다 · 앞 **\"인용\"** 뒤");
    // 슬랙은 태그가 없어 못 읽히는 쪽 마커 안쪽에 U+2060 을 끼운다(실측 2026-10-01). 노션은 그대로 그린다.
    assert_eq!(one("**설정(config)**을", Channel::SlackMarkdown), "**설정(config)\u{2060}**을");
    assert_eq!(one("①**\"인용\" 끝**", Channel::SlackMarkdown), "①**\u{2060}\"인용\" 끝**");
    // 겹친 강조 — 맞붙은 안쪽 마커 너머가 구두점이면 안쪽에도 끼운다(실측 2026-10-02).
    assert_eq!(one("***중요(필수)***를", Channel::SlackMarkdown), "***중요(필수)\u{2060}*\u{2060}**를");
    assert_eq!(one("①***\"인용\"*** 끝", Channel::SlackMarkdown), "①**\u{2060}*\u{2060}\"인용\"*** 끝");
    assert_eq!(one("**마통**이 · **(중요)** 다", Channel::SlackMarkdown), "**마통**이 · **(중요)** 다");
    assert_eq!(one("**설정(config)**을", Channel::NotionMarkdown), "**설정(config)**을");
    // 마커에 붙은 태그·주석이 벗겨지면 출력의 이웃이 바뀐다 — 그 자리는 태그로 낸다.
    assert_eq!(g("**x.**<font color=red>y</font> 끝"), "<strong>x.</strong>y 끝");
    assert_eq!(g("a<!-- c -->**(x** 끝"), "a<strong>(x</strong> 끝");
}

/// **GitHub 은 인라인 태그를 그리니 살린다.** LLM 이 `<sub>`·`<kbd>` 로 적은 뜻이 거기서는
/// 산다. **태그뿐인 줄만 벗긴다** — 줄 첫머리 여는 태그 뒤가 줄 끝까지 공백이면 GFM 이 HTML 블록을
/// 열어 뒤 줄의 마크다운이 글자로 보인다(실측). 봇 꼬리말 `<sub>모델 · 토큰</sub>` 처럼 태그 뒤에 글이
/// 오면 살린다(실사용 보고). 블록 태그(`div` `details`)와 새니타이저가 지우는 `font` 는 벗긴다.
#[test]
fn github_keeps_inline_tags_unless_the_line_is_only_tags() {
    let g = |s| one(s, Channel::GithubMarkdown);
    assert_eq!(g("H<sub>2</sub>O 와 <kbd>Ctrl</kbd> 줄<br>바꿈"), "H<sub>2</sub>O 와 <kbd>Ctrl</kbd> 줄<br>바꿈");
    assert_eq!(g("앞 <div>블록</div> <font color=red>빨강</font>"), "앞 블록 빨강");
    // 줄 첫머리라도 뒤에 글이 오면 살린다 — 봇 꼬리말.
    assert_eq!(g("본문\n\n<sub>모델 · 토큰</sub>"), "본문\n\n<sub>모델 · 토큰</sub>");
    assert_eq!(g("<sub>첫머리</sub> 뒤 <sub>둘</sub>"), "<sub>첫머리</sub> 뒤 <sub>둘</sub>");
    // 태그뿐인 줄은 벗기고, 짝인 닫는 태그도 벗긴다.
    assert_eq!(g("<sub>\n둘째 줄</sub> 끝"), "둘째 줄 끝");
    assert_eq!(g("앞\n<br>\n**굵게**"), "앞\n\n\n**굵게**");
    // 태그뿐인지는 출력으로 본다 — 뒤에 주석만 있으면 `<br>` 혼자 남아 HTML 블록이 된다.
    assert_eq!(g("<br><!-- x -->\n**굵게**"), "**굵게**");
    // `ins` 도 살린다. 블록 태그 `details` 는 벗긴다 — 줄 첫머리 `<details>` 는 HTML 블록을 열어 그
    // 안의 이스케이프가 글자로 보인다(내용은 남는다).
    assert_eq!(g("<ins>새</ins> 글"), "<ins>새</ins> 글");
    assert_eq!(g("<details><summary>약 ~40ms</summary>"), r"약 \~40ms");
    // 다른 채널은 그대로 벗긴다.
    assert_eq!(one("H<sub>2</sub>O", Channel::SlackMarkdown), "H2O");
}

/// **표 칸 안의 `<br>` 은 줄바꿈이 될 수 없다.** 칸 안에 줄바꿈이 들어가면 GFM 은 뒤를 새
/// 행으로 읽어 내용이 엉뚱한 열로 간다. GitHub 은 칸 안 `<br>` 을 그리니 그대로 둔다.
#[test]
fn br_inside_a_table_cell_keeps_the_row() {
    let input = "| a | 첫째<br>둘째 |\n|---|---|\n| 1 | 2 |";
    assert_eq!(one(input, Channel::GithubMarkdown), "| a | 첫째<br>둘째 |\n| --- | --- |\n| 1 | 2 |");
    assert_eq!(one(input, Channel::SlackMarkdown), "| a | 첫째 둘째 |\n| --- | --- |\n| 1 | 2 |");
    // 칸 밖은 여전히 줄바꿈이다(태그를 못 그리는 채널).
    assert_eq!(one("줄<br>바꿈", Channel::SlackMarkdown), "줄\n바꿈");
}

/// **`** 띄운 굵게 **` 는 글자다.** 열 수도 닫을 수도 없는 마커 둘이라 CommonMark 도
/// 슬랙도 글자로 둔다. 전에는 닫는 쪽만 삼켜 `** 띄운 굵게  는` 이 됐다 — 내용 손실이다.
#[test]
fn spaced_bold_markers_stay_as_text() {
    assert_eq!(one("** 배포 ** 는 금지", Channel::SlackMarkdown), "\\*\\* 배포 \\*\\* 는 금지");
    assert_eq!(one("** 배포 ** 는 금지", Channel::TelegramHtml), "** 배포 ** 는 금지");
    // 앞이 글자인 닫기는 여전히 닫는다 — `**굵게 **` 는 관대하게 굵게다.
    assert_eq!(one("**굵게 ** 끝", Channel::TelegramHtml), "<b>굵게 </b> 끝");
}

/// **슬랙 조각도 스팬 한가운데서 갈리지 않는다.** 12,000자 분할이 `` `main → main` ``
/// 의 공백에 떨어지면 두 메시지 다 백틱이 홀로 남았다 — 텔레그램 태그와 같은 규칙으로
/// 끊는 자리에서 닫고 다음 조각에서 다시 연다.
#[test]
fn slack_parts_close_and_reopen_spans() {
    let filler = "가나다 ".repeat(2997); // 11,988자 — 그 뒤의 공백은 스팬 안에만 있다
    let tail = "가".repeat(40);
    for span in [format!("`main → {tail}`"), format!("**굵은 말 {tail}**"), format!("~~취소 {tail}~~")] {
        let input = format!("{filler}{span}\n");
        let parts = render(&input, Channel::SlackMarkdown);
        assert!(parts.len() >= 2, "{span}: 나뉘어야 한다");
        for p in &parts {
            assert!(p.chars().count() <= Channel::SlackMarkdown.limit());
            assert_eq!(p.matches('`').count() % 2, 0, "백틱이 홀로 남았다: …{}", &p[p.len().saturating_sub(30)..]);
            assert_eq!(p.matches("**").count() % 2, 0, "`**` 가 홀로 남았다: …{}", &p[p.len().saturating_sub(30)..]);
            assert_eq!(p.matches("~~").count() % 2, 0, "`~~` 가 홀로 남았다: …{}", &p[p.len().saturating_sub(30)..]);
            // 닫는 마커 앞과 여는 마커 뒤에 공백이 오면 마커가 아니라 글자다.
            for m in ["**", "~~", "`"] {
                assert!(!p.ends_with(&format!(" {m}")), "공백 뒤에 닫았다: …{}", &p[p.len().saturating_sub(30)..]);
                assert!(!p.starts_with(&format!("{m} ")), "공백 앞에서 열었다: {}…", &p[..p.len().min(30)]);
            }
        }
    }
}

/// **공백 없는 긴 강조를 글자로 끊어도 조각이 한도를 지킨다.** 닫는 마커가 덩어리 끝에
/// 있으면 예산을 "열린 것 없음"으로 재서, 한도까지 채운 뒤 닫는 마커를 붙여 넘겼다.
#[test]
fn a_long_space_free_span_is_cut_within_the_limit() {
    // 가장 큰 한도보다 길어야 모든 채널이 나눈다. 한도가 없는 채널(html)은 나누지 않으니 뺀다.
    let splits = |c: &Channel| c.limit() < usize::MAX;
    let longest = Channel::all().iter().filter(|c| splits(c)).map(|c| c.limit()).max().expect("채널이 있다");
    let input = format!("**{}**", "a".repeat(longest + longest / 2));
    for channel in Channel::all().into_iter().filter(splits) {
        let parts = render(&input, channel);
        assert!(parts.len() > 1, "{}: 나뉘어야 한다", channel.name());
        for p in &parts {
            let n = p.chars().count();
            assert!(n <= channel.limit(), "{}: {n}자 조각 — 한도 {}", channel.name(), channel.limit());
        }
    }
}

// ── 고친 것 ─────────────────────────────────────────────────────────

/// **정규화가 고친 것을 센다.** 모델이 얼마나 자주 서식을 깨는지 재는 데 쓴다.
#[test]
fn repairs_count_what_the_normalizer_fixed() {
    let out = mdwire::render_with("**영향 범위\n```ts\nconst a = `b;\n", Channel::TelegramHtml, mdwire::Options::default());
    assert_eq!(out.repairs.closed_emphasis, 1, "{:?}", out.repairs);
    assert_eq!(out.repairs.closed_fence, 1, "{:?}", out.repairs);

    let out = mdwire::render_with("앞 ` 뒤 **굵게** 와 꼬리**", Channel::TelegramHtml, mdwire::Options::default());
    assert_eq!(out.repairs.reverted_code_span, 1, "{:?}", out.repairs);
    assert_eq!(out.repairs.dropped_marker, 1, "{:?}", out.repairs);

    // 멀쩡한 입력은 아무것도 안 고친다.
    let out = mdwire::render_with("**굵게** 와 `코드`\n```\n펜스\n```", Channel::SlackMarkdown, mdwire::Options::default());
    assert!(!out.repairs.any(), "{:?}", out.repairs);

    // 표 셀에서 고친 것도 센다 — 셀을 그리는 인라인이 따로 돌아도 문서의 것이다.
    for ch in [Channel::SlackMarkdown, Channel::TelegramHtml] {
        let out = mdwire::render_with("| a |\n|---|\n| **x |", ch, mdwire::Options::default());
        assert_eq!(out.repairs.closed_emphasis, 1, "{ch:?} {:?}", out.repairs);
    }
}

/// 스트리밍도 같은 수를 센다 — 조각 크기와 무관하게.
#[test]
fn streamer_counts_the_same_repairs() {
    let input = "**영향 범위\n다음 줄\n\n앞 ` 뒤 꼬리**\n```ts\nconst a = 1;";
    let batch = mdwire::render_with(input, Channel::TelegramHtml, mdwire::Options::default());
    for size in [1usize, 3, 64] {
        let mut s = Streamer::new(Channel::TelegramHtml);
        let mut got = String::new();
        let chars: Vec<char> = input.chars().collect();
        for chunk in chars.chunks(size) {
            s.push_into(&chunk.iter().collect::<String>(), &mut got);
        }
        s.finish_into(&mut got);
        assert_eq!(got, batch.parts.join(""), "조각 {size}");
        assert_eq!(s.repairs(), batch.repairs, "조각 {size}");
    }
}

/// **붙든 구문을 이어서 훑어도 답은 같아야 한다.** 안 닫힌 `[`·`<!--` 는 훑던 자리를 기억해 두고
/// 새 꼬리만 보는데, 그 기억이 조각 경계·중첩·뒤늦은 닫힘에서 틀리면 스트리밍이 완성본과
/// 갈린다. 모든 조각 크기로 흘려 본다.
#[test]
fn resumed_hold_scans_agree_with_batch() {
    let inputs = [
        "앞 [긴 텍스트 [중첩] 계속](https://x.io/a) 뒤",
        "[a](1.[b](url) 끝",
        "[텍스트] 링크 아님, 그리고 [둘](u)",
        "앞 <!-- 주석 - -- 아직 --> 뒤 **굵게**",
        "<!-- 안 닫힌 주석 [x](y) 끝까지",
        "[안 닫힌 링크 <!-- 주석 --> 끝까지",
        "**굵게 [링크](u) <!--c--> 끝**",
        "앞 [y](https://a.test/A_(B_(C))_d) 뒤 [z](u_(1) 그리고 (끝)",
        "[a](b\\(c\\)) [d](e\\) [f](g_(h)를 [i](j k) (l) [m](n\\\\(o))",
        "[a](x_(1 그리고 [b](https://b.test) 끝) ((",
    ];
    for input in inputs {
        for channel in [Channel::TelegramHtml, Channel::SlackMarkdown, Channel::SlackMrkdwn] {
            let batch = render(input, channel).join("");
            let chars: Vec<char> = input.chars().collect();
            for size in 1..=chars.len() {
                let mut s = Streamer::new(channel);
                let mut got = String::new();
                for chunk in chars.chunks(size) {
                    s.push_into(&chunk.iter().collect::<String>(), &mut got);
                }
                s.finish_into(&mut got);
                assert_eq!(got, batch, "{input:?} · {} · 조각 {size}", channel.name());
            }
        }
    }
}

// ── 브라우저 HTML ─────────────────────────────────────────────────────

/// **블록까지 태그로 그린다.** 헤딩·문단·목록·인용·코드블록·표·구분선. 드로어가 줄마다
/// 정규식으로 그리던 것에서 실측으로 깨지던 것들(줄 넘는 굵게, 헤딩·목록이 글자로 보임)이다.
#[test]
fn html_renders_blocks_as_tags() {
    let h = |s| one(s, Channel::Html);
    assert_eq!(h("## 제목"), "<h2>제목</h2>");
    assert_eq!(h("문단 **굵게\n이어짐** 끝"), "<p>문단 <strong>굵게<br>\n이어짐</strong> 끝</p>");
    assert_eq!(h("> 인용\n> 둘째"), "<blockquote>인용<br>\n둘째</blockquote>");
    assert_eq!(h("```ts\na < b\n```"), "<pre><code class=\"language-ts\">a &lt; b</code></pre>");
    assert_eq!(h("---"), "<hr>");
    assert_eq!(
        h("| a | b |\n|---|--:|\n| **x** | 1 |"),
        "<table>\n<thead><tr><th>a</th><th style=\"text-align:right\">b</th></tr></thead>\n\
         <tbody><tr><td><strong>x</strong></td><td style=\"text-align:right\">1</td></tr></tbody>\n</table>"
    );
}

/// **목록은 들여쓰기로 중첩을 연다.** 더 깊으면 항목 안에 새 목록, 얕으면 그만큼 닫는다.
/// 1 이 아닌 번호로 시작하는 번호 목록은 번호를 잇는다.
#[test]
fn html_nests_lists_by_indent() {
    let h = |s| one(s, Channel::Html);
    assert_eq!(
        h("- 하나\n  - 둘\n    1. 셋\n- 넷"),
        "<ul><li>하나\n<ul><li>둘\n<ol><li>셋\n</li></ol></li></ul></li><li>넷</li></ul>"
    );
    assert_eq!(h("3. 삼\n4. 사"), "<ol start=\"3\"><li>삼\n</li><li>사</li></ol>");
    // 같은 깊이에서 종류가 바뀌면 목록을 갈아 낀다.
    assert_eq!(h("- 가\n1. 나"), "<ul><li>가\n</li></ul><ol><li>나</li></ol>");
    // 빈 줄로 띄운 목록(loose list)도 한 목록이다 — 빈 줄 뒤 들여쓴 항목이 밖으로 빠지면 안 된다.
    let loose = h("- a\n\n  - b\n\n- c");
    assert!(loose.starts_with("<ul><li>a") && loose.contains("<ul><li>b") && loose.ends_with("</li><li>c</li></ul>"), "{loose}");
    assert_eq!(loose.matches("<ul>").count(), 2, "{loose}");
    // 목록 뒤에 빈 줄을 두고 문단이 오면 목록은 거기서 닫힌다.
    assert_eq!(h("- a\n\n문단"), "<ul><li>a</li></ul>\n\n<p>문단</p>");
}

/// **`innerHTML` 로 들어가는 출력이다.** 글자는 이스케이프하고, `javascript:` 링크는 글로
/// 떨어뜨리고, 원문 태그는 속성을 버린 이름만 살린다. 짝이 안 맞는 원문 태그는 강조와 같은
/// 스택에서 맞춘다 — 퍼즈가 `<sub>` 만 열고 끝난 입력에서 잡았다.
#[test]
fn html_output_is_safe_for_inner_html() {
    let h = |s| one(s, Channel::Html);
    assert_eq!(h("1 < 2 & `a<b>`"), "<p>1 &lt; 2 &amp; <code>a&lt;b&gt;</code></p>");
    assert_eq!(h("[나쁨](javascript:alert) [좋음](https://a.com)"), "<p>나쁨 (javascript:alert) <a href=\"https://a.com\">좋음</a></p>");
    assert_eq!(h("[메일](MAILTO:a@b.c)"), "<p><a href=\"MAILTO:a@b.c\">메일</a></p>");
    assert_eq!(h("H<sub onclick=\"x()\">2</sub>O"), "<p>H<sub>2</sub>O</p>");
    assert_eq!(h("<div>블록</div> <script>x</script>"), "<p>블록 &lt;script&gt;x&lt;/script&gt;</p>");
    assert_eq!(h("**a<sub>b**c</sub>"), "<p><strong>a<sub>b</sub></strong>c</p>");
    assert_eq!(h("<sub>안 닫힘 뒤 </b> 끝"), "<p><sub>안 닫힘 뒤  끝</sub></p>");
    // 줄을 넘은 코드 스팬이 안 닫혀 글자로 되돌아가도 줄바꿈 `<br>` 은 남는다.
    assert_eq!(h("앞 `a\nb 뒤"), "<p>앞 `a<br>\nb 뒤</p>");
    assert_eq!(h("- 앞 `a\n  b 뒤"), "<ul><li>앞 `a<br>\n  b 뒤</li></ul>");
    // 코드펜스 info 는 속성값이라 `"` 까지 escape 한다 — 속성 주입을 막는다. 언어는 첫
    // 단어뿐이라 공백 없이 붙인 주입으로 잰다.
    assert_eq!(
        h("```x\"onmouseover=\"alert(1)\ncode\n```"),
        "<pre><code class=\"language-x&quot;onmouseover=&quot;alert(1)\">code</code></pre>"
    );
}

/// **스트리밍 누적본에 `close_open` 을 붙이면 언제나 균형 잡힌 HTML 이다.** 브라우저에
/// 토큰이 오는 대로 `innerHTML` 을 갈아 끼우는 쓰임새의 계약이다. 한 글자씩 흘리며 매번 잰다.
#[test]
fn html_streaming_snapshot_is_always_balanced() {
    let input = "## 제목\n\n문단 **굵게** 와 `코드`\n\n- 하나\n  - 둘 <sub>x</sub>\n- 셋\n\n> 인용\n\n```\nfence\n```\n| a | b |\n|---|---|\n| 1 | 2 |\n";
    let mut s = mdwire::Streamer::new(Channel::Html);
    let mut acc = String::new();
    for ch in input.chars() {
        s.push_into(ch.encode_utf8(&mut [0; 4]), &mut acc);
        let mut snap = acc.clone();
        s.close_open(&mut snap);
        assert!(balanced_html(&snap), "균형이 깨진 스냅숏: {snap}");
    }
    s.finish_into(&mut acc);
    assert_eq!(acc, render(input, Channel::Html).join(""));
    assert!(balanced_html(&acc));
}

fn balanced_html(s: &str) -> bool {
    let mut stack: Vec<String> = Vec::new();
    let mut rest = s;
    while let Some(at) = rest.find('<') {
        let Some(end) = rest[at..].find('>') else { return false };
        let tag = &rest[at + 1..at + end];
        rest = &rest[at + end + 1..];
        let name: String = tag.trim_start_matches('/').chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
        if matches!(name.as_str(), "br" | "hr") {
            continue;
        }
        if tag.starts_with('/') {
            if stack.pop().as_deref() != Some(name.as_str()) {
                return false;
            }
        } else {
            stack.push(name);
        }
    }
    stack.is_empty()
}

/// **살려 둔 원문 태그도 조각 경계에서 닫고 다시 연다**(GitHub 65,536 분할). 안 그러면 앞
/// 조각은 `<sub>` 가 열린 채 끝나고 뒤 조각은 `</sub>` 만 들고 시작한다(리뷰에서 나왔다).
/// 줄 첫머리에서 벗긴 태그는 이름이 맞는 닫는 태그만 벗기고, 표 칸 첫머리는 줄 첫머리가 아니다.
#[test]
fn github_kept_tags_survive_splits_and_match_by_name() {
    let input = format!("x <sub>{}</sub> 끝", "가나 ".repeat(30_000));
    let parts = render(&input, Channel::GithubMarkdown);
    assert!(parts.len() > 1);
    for p in &parts {
        assert_eq!(p.matches("<sub>").count(), p.matches("</sub>").count(), "조각 안에서 짝이 안 맞는다");
    }
    let g = |s| one(s, Channel::GithubMarkdown);
    assert_eq!(g("<sub>foo <kbd>x</kbd></sub> 뒤"), "<sub>foo <kbd>x</kbd></sub> 뒤");
    assert_eq!(g("<sub>\nfoo <kbd>x</kbd></sub> 뒤"), "foo <kbd>x</kbd> 뒤");
    assert_eq!(g("| <sub>h</sub> | b |\n|---|---|\n| 1 | 2 |"), "| <sub>h</sub> | b |\n| --- | --- |\n| 1 | 2 |");
    assert_eq!(g("앞 <SPAN style=\"x\">가</SPAN>"), "앞 <span>가</span>");
}

/// **한도는 호출자가 정한다.** plain 을 텔레그램 폴백으로 보내면 12,000 이 아니라 4096 이어야
/// 한다 — 12,000 으로 나눈 7,153자 조각이 400 을 받았다(실측). 텔레그램 링크를 글로 내리는
/// 판정도 그 한도를 따른다.
#[test]
fn caller_limit_overrides_the_channel_limit() {
    let long = "가나다 ".repeat(3000);
    assert_eq!(render(&long, Channel::Plain).len(), 1);
    let opts = mdwire::Options { limit: Some(4096), ..Default::default() };
    let parts = mdwire::render_with(&long, Channel::Plain, opts).parts;
    assert!(parts.len() > 1 && parts.iter().all(|p| p.chars().count() <= 4096));
    // 한도보다 긴 주소는 링크로 내지 않는다 — 채널 한도가 아니라 호출자 한도 기준이다.
    let url = format!("https://a.com/{}", "x".repeat(300));
    let input = format!("[문서]({url})");
    let opts = mdwire::Options { limit: Some(mdwire::MIN_LIMIT), ..Default::default() };
    let out = mdwire::render_with(&input, Channel::TelegramHtml, opts).parts.join("");
    assert!(!out.contains("<a href"), "한도 256 에 300자 주소 링크: {out}");
}

/// **조각마다 다시 여는 마크업이 출력을 불리지 않는다.** 주소가 한도의 절반쯤인 링크에 긴 글이 붙거나
/// (텔레그램 43KB → 241MB, `mrkdwn` 42KB → 125MB), 원문 인라인 태그가 수천 겹이면(GitHub 70KB → 4GB)
/// 조각마다 마크업만 다시 열다 내용이 한 글자씩만 들어갔다. 출력은 입력의 두 배 안쪽이고 조각은 한도를 지킨다.
#[test]
fn reopened_markup_does_not_amplify_output() {
    let link = |url: usize| format!("[{}](https://e.test/{})", "a ".repeat(20_000), "x".repeat(url));
    let cases = [
        (Channel::TelegramHtml, link(3000), None),
        (Channel::TelegramHtml, link(4000), None),
        (Channel::TelegramHtml, link(120), Some(mdwire::MIN_LIMIT)),
        (Channel::SlackMrkdwn, link(2000), None),
        (Channel::GithubMarkdown, "<sub>".repeat(8000) + &"a ".repeat(20_000), None),
        (Channel::GithubMarkdown, "<sub>".repeat(30) + &"a ".repeat(2000), Some(mdwire::MIN_LIMIT)),
    ];
    for (channel, input, limit) in cases {
        let opts = mdwire::Options { limit, ..Default::default() };
        let limit = limit.unwrap_or(channel.limit());
        let parts = mdwire::render_with(&input, channel, opts).parts;
        let out: usize = parts.iter().map(|p| p.chars().count()).sum();
        let name = channel.name();
        assert!(out <= input.chars().count() * 2, "{name}: 입력 {}자가 출력 {out}자", input.chars().count());
        assert!(parts.iter().all(|p| p.chars().count() <= limit), "{name}: 한도를 넘은 조각");
    }
    // 주소가 길어도 링크 전체가 한 통에 들어가면 링크로 둔다.
    let short = format!("[문서](https://e.test/{})", "x".repeat(3000));
    assert!(render(&short, Channel::TelegramHtml).join("").contains("<a href"));
}

/// **한도가 마크업보다 작아도 태그 한가운데서 가르지 않는다.** 한도 1 로 텔레그램 `**x**` 를 나누면
/// `<` · `b` · `></b>` 가 됐다(리뷰에서 나왔다) — 최소 한도([`mdwire::MIN_LIMIT`])로 올린다. 브라우저
/// 채널은 분할기가 블록 태그를 여닫지 않아 한도를 보지 않는다.
#[test]
fn tiny_limits_are_raised_and_html_never_splits() {
    let tiny = mdwire::Options { limit: Some(1), ..Default::default() };
    assert_eq!(mdwire::render_with("**x**", Channel::TelegramHtml, tiny.clone()).parts, vec!["<b>x</b>"]);
    assert_eq!(mdwire::render_with("abcdefghijklmnop", Channel::Html, tiny).parts, vec!["<p>abcdefghijklmnop</p>"]);
    let long = "가나다 ".repeat(300);
    let parts = mdwire::render_with(&long, Channel::Plain, mdwire::Options { limit: Some(10), ..Default::default() }).parts;
    assert!(parts.len() > 1 && parts.iter().all(|p| p.chars().count() <= mdwire::MIN_LIMIT));
}

/// **브라우저 채널의 정책은 호출자가 정한다** — 줄바꿈, 이미지, 스킴. 기본값이 가장
/// 보수적이다: `<br>`, 이미지는 링크로만(누르기 전엔 아무것도 안 불러온다), `http(s)`·`mailto`.
#[test]
fn html_policy_options() {
    use mdwire::{HtmlOptions, Images, LineBreaks, Options};
    let input = "첫 줄\n둘째 ![고양이](https://a.com/c.png) [전화](tel:010) ![나쁨](javascript:x)";
    let h = |html: HtmlOptions| {
        mdwire::render_with(input, Channel::Html, Options { html, ..Default::default() }).parts.join("")
    };
    assert_eq!(
        h(HtmlOptions::default()),
        "<p>첫 줄<br>\n둘째 <a href=\"https://a.com/c.png\">고양이</a> 전화 (tel:010) 나쁨 (javascript:x)</p>"
    );
    assert!(h(HtmlOptions { line_breaks: LineBreaks::Space, ..Default::default() }).starts_with("<p>첫 줄\n둘째"));
    // 불러오기로 해도 허용 스킴이 아닌 주소는 이미지가 되지 않는다.
    let load = h(HtmlOptions { images: Images::Load, ..Default::default() });
    assert!(load.contains("<img src=\"https://a.com/c.png\" alt=\"고양이\">") && load.contains("나쁨 (javascript:x)"));
    // 목록을 주면 그것만 받는다 — 기본값에 더하는 것이 아니다.
    let tel = h(HtmlOptions { schemes: Some(vec!["https".into(), "TEL".into()]), ..Default::default() });
    assert!(tel.contains("<a href=\"tel:010\">전화</a>"));
    let only_tel = h(HtmlOptions { schemes: Some(vec!["tel".into()]), ..Default::default() });
    assert!(only_tel.contains("고양이 (https://a.com/c.png)"));
    // 다른 채널의 이미지 — 텔레그램은 링크, GitHub 은 이미지 구문 그대로.
    assert_eq!(one("![고양이](https://a.com/c.png)", Channel::TelegramHtml), "<a href=\"https://a.com/c.png\">고양이</a>");
    assert_eq!(one("![고양이](https://a.com/c.png)", Channel::GithubMarkdown), "![고양이](https://a.com/c.png)");
    // 스트리밍 — 조각 끝의 `!` 는 다음 글자가 `[` 인지 볼 때까지 붙든다.
    let mut s = mdwire::Streamer::new(Channel::Html);
    let mut acc = String::new();
    for piece in ["사진 !", "[고양이](https://a.com/c.png) 끝!"] {
        s.push_into(piece, &mut acc);
    }
    s.finish_into(&mut acc);
    assert_eq!(acc, render("사진 ![고양이](https://a.com/c.png) 끝!", Channel::Html).join(""));
}

/// 대체 글에 서식이 있어도 속성은 글자다. 엔티티는 한 번만 escape하고, 차단된 이미지는
/// 링크 폴백의 본문 서식을 유지한다. 완성본·스트리밍·미리보기가 모두 같은 속성을 낸다.
#[test]
fn loaded_image_alt_is_plain_text() {
    use mdwire::{HtmlOptions, Images, Options};
    let opts = Options { html: HtmlOptions { images: Images::Load, ..Default::default() }, ..Default::default() };
    for (input, alt) in [
        ("![**cat**](https://e.test/p.png)", "cat"),
        ("![a & <b>bold</b> \"q\" `x<y>`](https://e.test/p.png)", "a &amp; bold &quot;q&quot; x&lt;y&gt;"),
        ("![&lt;](https://e.test/p.png)", "&lt;"),
        ("![<script>cat</script>](https://e.test/p.png)", "&lt;script&gt;cat&lt;/script&gt;"),
    ] {
        let want = format!("<p><img src=\"https://e.test/p.png\" alt=\"{alt}\"></p>");
        assert_eq!(mdwire::render_with(input, Channel::Html, opts.clone()).parts.join(""), want);
        let mut s = Streamer::with_options(Channel::Html, opts.clone());
        let mut acc = String::new();
        for c in input.chars() { s.push_into(&c.to_string(), &mut acc); }
        let preview = format!("{acc}{}", s.preview());
        s.finish_into(&mut acc);
        assert_eq!(acc, want);
        assert_eq!(preview, want);
    }
    assert_eq!(
        mdwire::render_with("![**cat**](javascript:x)", Channel::Html, opts).parts.join(""),
        "<p><strong>cat</strong> (javascript:x)</p>"
    );
}

/// 링크 라벨 안의 링크·오토링크·이미지 폴백은 주소를 남기되 <a>를 겹치지 않는다.
#[test]
fn html_link_labels_never_nest_anchors() {
    for (input, label) in [
        ("[[**cat**](https://inner.test)](https://outer.test)", "<strong>cat</strong> (https://inner.test)"),
        ("[<https://inner.test>](https://outer.test)", "https://inner.test"),
        ("[![**cat**](https://inner.test/p.png)](https://outer.test)", "<strong>cat</strong> (https://inner.test/p.png)"),
    ] {
        let want = format!("<p><a href=\"https://outer.test\">{label}</a></p>");
        assert_eq!(one(input, Channel::Html), want);
        let mut s = Streamer::new(Channel::Html);
        let mut acc = String::new();
        for c in input.chars() { s.push_into(&c.to_string(), &mut acc); }
        s.finish_into(&mut acc);
        assert_eq!(acc, want);
        assert_eq!(tg(input).matches("<a ").count(), 1);
    }
    let opts = mdwire::Options { html: mdwire::HtmlOptions { images: mdwire::Images::Load, ..Default::default() }, ..Default::default() };
    assert_eq!(
        mdwire::render_with("[![**cat**](https://inner.test/p.png)](https://outer.test)", Channel::Html, opts).parts.join(""),
        "<p><a href=\"https://outer.test\"><img src=\"https://inner.test/p.png\" alt=\"cat\"></a></p>"
    );
}

/// 바깥 링크가 `<a>`가 되지 못하면 안쪽 링크는 살아야 한다. 라벨 깊이만 보고 내리면 링크가 하나도 안 남는다.
#[test]
fn inner_links_survive_when_the_outer_link_is_not_an_anchor() {
    assert_eq!(one("[[docs](https://ok.test)](javascript:x)", Channel::Html), "<p><a href=\"https://ok.test\">docs</a> (javascript:x)</p>");
    assert_eq!(one("[<https://in.test>](javascript:x)", Channel::Html), "<p><a href=\"https://in.test\">https://in.test</a> (javascript:x)</p>");
    // 텔레그램에서 바깥 주소가 한도를 넘어 글자로 내려갈 때도 같다.
    let long = format!("https://e.test/{}", "x".repeat(5000));
    let got = render(&format!("[[docs](https://ok.test)]({long})"), Channel::TelegramHtml).join("");
    assert!(got.starts_with("<a href=\"https://ok.test\">docs</a> ("), "{}", &got[..80]);
}

/// 표 칸 안 링크 라벨의 `<br>`. 라벨도 칸 안이라 줄을 바꾸면 행이 갈린다.
#[test]
fn link_labels_in_cells_keep_the_row() {
    let input = "| a | b |\n|---|---|\n| [x<br>y](https://e.test) | z |";
    assert!(one(input, Channel::SlackMarkdown).ends_with("| [x y](https://e.test) | z |"));
    assert!(one(input, Channel::Plain).ends_with("x y (https://e.test) | z"));
}

/// 닫히지 않은 대괄호마다 같은 꼬리를 다시 훑던 입력. 큰 줄을 완성본과 스트리밍 끝에서 본다.
#[test]
fn long_unclosed_brackets_preserve_text() {
    let input = "[".repeat(100_000);
    let want = format!("<p>{input}</p>");
    assert_eq!(one(&input, Channel::Html), want);
    let mut s = Streamer::new(Channel::Html);
    let mut acc = String::new();
    for chunk in input.as_bytes().chunks(4096) { s.push_into(std::str::from_utf8(chunk).unwrap(), &mut acc); }
    s.finish_into(&mut acc);
    assert_eq!(acc, want);
    assert_eq!(one("[[broken [**ok**](https://e.test)", Channel::Html), "<p>[[broken <a href=\"https://e.test\"><strong>ok</strong></a></p>");
}

/// 큰 줄에서 레거시 `mrkdwn` 도 글을 그대로 둔다 — 링크·엔티티 경로가 다르다.
#[test]
fn long_unclosed_brackets_preserve_text_in_mrkdwn() {
    // 스트리밍은 나누지 않으니 한도 없이 낸 완성본과 견준다.
    let whole = mdwire::Options { limit: Some(usize::MAX), ..Default::default() };
    for input in ["[".repeat(100_000), "[a <".repeat(5_000), "*_".repeat(50_000)] {
        let want = mdwire::render_with(&input, Channel::SlackMrkdwn, whole.clone()).parts.join("");
        let mut s = Streamer::new(Channel::SlackMrkdwn);
        let mut acc = String::new();
        for chunk in input.as_bytes().chunks(4096) { s.push_into(std::str::from_utf8(chunk).unwrap(), &mut acc); }
        s.finish_into(&mut acc);
        assert_eq!(acc, want);
    }
}

/// 닫히지 않은 `[[` 마다 위키링크의 `]]` 를 줄 끝까지 다시 찾던 입력(옵시디언). 위와 같은 큰 줄과 안 닫힌
/// 위키링크가 이어진 줄을 완성본과 스트리밍 끝에서 본다.
#[test]
fn long_unclosed_wikilinks_preserve_text() {
    for input in ["[".repeat(100_000), "[[a ".repeat(25_000)] {
        let want = input.trim_end();
        assert_eq!(one(&input, Channel::ObsidianMarkdown), want);
        let mut s = Streamer::new(Channel::ObsidianMarkdown);
        let mut acc = String::new();
        for chunk in input.as_bytes().chunks(4096) { s.push_into(std::str::from_utf8(chunk).unwrap(), &mut acc); }
        s.finish_into(&mut acc);
        assert_eq!(acc, want);
    }
    // 안 닫힌다고 본 것은 그 줄까지다. 되돌린 코드 스팬은 줄바꿈째 다시 읽는데, 줄바꿈 뒤의 `[[` 는 다시
    // 찾는다. 빈 `[[]]` 바로 뒤도 다시 찾는다.
    let o = |s| one(s, Channel::ObsidianMarkdown);
    assert_eq!(o("`[[5~6 [[7~8\n[[9~0]] [[1~"), "`[[5\\~6 [[7\\~8\n[[9~0]] [[1\\~");
    assert_eq!(o("[[]][[5~6]]"), "[[]][[5~6]]");
}

/// 인라인 태그마다 "태그뿐인 줄인가"를 줄 끝까지 다시 재던 입력(브라우저 채널). 짝 없는 태그는 내용이 없어
/// 빈 문단이 된다. 큰 줄을 완성본과 스트리밍 끝에서 본다.
#[test]
fn long_runs_of_inline_tags_stay_linear() {
    for input in ["<sub>".repeat(100_000), "</sub>".repeat(100_000)] {
        assert_eq!(one(&input, Channel::Html), "<p></p>");
        let mut s = Streamer::new(Channel::Html);
        let mut acc = String::new();
        for chunk in input.as_bytes().chunks(4096) { s.push_into(std::str::from_utf8(chunk).unwrap(), &mut acc); }
        s.finish_into(&mut acc);
        assert_eq!(acc, "<p></p>");
    }
}

/// 라벨 재귀가 프로세스를 죽이던 입력. 한도 뒤의 원문도 HTML 본문으로 escape해야 한다.
#[test]
fn deeply_nested_targets_do_not_exhaust_the_stack() {
    let input = "[".repeat(10_000) + "x <script> &" + &"](https://e.test)".repeat(10_000);
    let got = one(&input, Channel::Html);
    assert!(got.contains("x &lt;script&gt; &amp;"));
    assert!(got.ends_with("</a></p>"));
    let mut s = Streamer::new(Channel::Html);
    let mut acc = String::new();
    for chunk in input.as_bytes().chunks(4096) { s.push_into(std::str::from_utf8(chunk).unwrap(), &mut acc); }
    s.finish_into(&mut acc);
    assert_eq!(acc, got);
}

/// **미리보기는 붙든 것을 먼저 그린다.** 확정분은 여는 `**` 앞에서 멈추지만, 미리보기는 닫아서
/// 보여 준다. 표는 지금까지 온 행으로, 코드 스팬은 닫는 백틱을 넣어서.
#[test]
fn preview_draws_what_push_holds() {
    fn snap(channel: Channel, input: &str) -> (String, String) {
        let mut s = Streamer::new(channel);
        let mut acc = String::new();
        s.push_into(input, &mut acc);
        let tail = s.preview().to_string();
        (acc, tail)
    }
    assert_eq!(snap(Channel::TelegramHtml, "앞말 **굵"), ("앞말 ".into(), "<b>굵</b>".into()));
    assert_eq!(snap(Channel::TelegramHtml, "앞 `코드"), ("앞 ".into(), "<code>코드</code>".into()));
    // 닫는 백틱이 조각 끝에 붙들려 있어도, 줄을 넘어 열려 있어도 코드로 닫는다 — 닫는 백틱을
    // 입력으로 흘려 넣던 때는 `` ` `` 두 개가 합쳐지고, 새 줄 첫머리의 펜스로 읽혔다(자체 리뷰).
    for (channel, input) in [
        (Channel::TelegramHtml, "앞 `코드`"),
        (Channel::TelegramHtml, "앞 `코드` "),
        (Channel::Html, "> a ```b\n"),
        (Channel::Html, "> a `b\n"),
        (Channel::Html, "- a `b\n"),
    ] {
        let (acc, tail) = snap(channel, input);
        let got = acc + &tail;
        assert!(!got.contains('`') && !got.contains("<pre>"), "{input:?} → {got:?}");
    }
    let (acc, tail) = snap(Channel::Html, "| a | b |\n|---|---|\n| 1 | 2 |\n| 3");
    assert!(acc.is_empty() && tail.starts_with("<table>") && tail.contains("<td>1</td>"), "{tail}");
    // 미리보기는 상태를 바꾸지 않는다 — 이어서 흘린 결과가 일괄 렌더와 같다.
    let mut s = Streamer::new(Channel::TelegramHtml);
    let mut acc = String::new();
    for c in ["앞 **굵", "게** `코", "드` 끝"] {
        s.push_into(c, &mut acc);
        let _ = s.preview();
    }
    s.finish_into(&mut acc);
    assert_eq!(acc, render("앞 **굵게** `코드` 끝", Channel::TelegramHtml).concat());
}

/// Slack's `chat.update` rejects turning a line already stored as text into a table, so the
/// `slack-markdown` preview must never draw a table's header line as text. Lines that turn out not
/// to be a table still come out, and other channels draw the header right away.
///
/// 슬랙 `chat.update` 는 이미 글로 저장된 줄을 표로 바꾸지 못한다. 그래서 `slack-markdown` 미리보기는
/// 표의 머리글 줄을 글로 그리면 안 된다. 표가 아닌 줄은 그대로 나오고, 다른 채널은 머리글을 바로 그린다.
#[test]
fn slack_preview_holds_the_table_header_until_the_delimiter_row() {
    let frames = |channel: Channel, input: &str| -> Vec<String> {
        let mut s = Streamer::new(channel);
        let mut acc = String::new();
        input
            .chars()
            .map(|c| {
                s.push_into(c.encode_utf8(&mut [0; 4]), &mut acc);
                format!("{acc}{}", s.preview())
            })
            .collect()
    };
    let table = "| 환경 | 재현 |\n|:--|---|\n| 운영 | 예 |\n";
    for before in ["", "앞 문단\n\n", "앞 문단\n", "## 제목\n\n", "- 항목\n", "> 인용\n", "| a |\n|---|\n| 1 |\n\n"] {
        for input in [format!("{before}{table}"), format!("{before}{table}").replace('\n', "\r\n")] {
            let all = frames(Channel::SlackMarkdown, &input);
            for f in &all {
                assert!(!f.contains("환") || f.contains("| 환경 | 재현 |\n| --- | --- |"), "{input:?} → {f:?}");
            }
            assert_eq!(all.last().unwrap(), &render(&input, Channel::SlackMarkdown).concat());
        }
    }
    let snap = |channel: Channel, input: &str| frames(channel, input).pop().unwrap();
    // Held: the `|` line, and the next line while it can still be the delimiter row.
    // 붙든다: `|` 줄, 그리고 다음 줄이 아직 구분선이 될 수 있는 동안.
    for input in ["|", "  | a", "| a | b |", "| a | b |\r", "| a | b |\n", "| a | b |\n|", "| a | b |\n|---|", "| a | b |\n|:-", "| a | b |\n\u{a0}", "| a | b |\n\u{a0}|-\u{a0}"] {
        assert_eq!(snap(Channel::SlackMarkdown, input), "", "{input:?}");
        assert_ne!(snap(Channel::TelegramHtml, input), "", "{input:?}");
    }
    // Released: the next line cannot be a matching delimiter row.
    // 푼다: 다음 줄이 맞는 구분선이 될 수 없다.
    for input in ["|x| 는 절댓값\n다", "|x|\n|-|-", "| a | b |\n\n", "| a | b |\n- c", "| a | b |\n| c"] {
        assert!(snap(Channel::SlackMarkdown, input).starts_with('|'), "{input:?}");
    }
    // A `|` line inside a code fence or a table body is not a header.
    // 코드펜스와 표 본문의 `|` 줄은 머리글이 아니다.
    assert!(snap(Channel::SlackMarkdown, "```\n| a").contains("| a"));
    assert!(snap(Channel::SlackMarkdown, "| a |\n|---|\n| 본문").contains("본문"));
    // Input that ends on a held line still comes out in full.
    // 붙든 줄에서 입력이 끝나도 다 나온다.
    let mut s = Streamer::new(Channel::SlackMarkdown);
    let mut acc = String::new();
    s.push_into("| a | b |\n|---", &mut acc);
    assert_eq!(s.preview(), "");
    s.finish_into(&mut acc);
    assert_eq!(acc, "| a | b |\n|---");
    assert!(s.revised());
}

/// **`revised` — 마지막 화면을 다시 그려야 하는가.** 소비자(텔레그램 편집)가 정할 수 있게
/// 마지막 미리보기와 완성본이 다른지만 알려 준다.
#[test]
fn revised_tells_whether_the_last_preview_was_final() {
    let run = |chunks: &[&str], preview_last: bool| {
        let mut s = Streamer::new(Channel::TelegramHtml);
        let mut acc = String::new();
        for c in chunks {
            s.push_into(c, &mut acc);
        }
        if preview_last {
            let _ = s.preview();
        }
        s.finish_into(&mut acc);
        s.revised()
    };
    assert!(!run(&["앞 **굵게** 끝"], true), "마지막 미리보기가 곧 완성본");
    assert!(run(&["앞 `안 닫힌 코드"], true), "미리보기는 코드로, 완성본은 글자로");
    assert!(run(&["앞 **굵게** 끝"], false), "미리보기를 안 했으면 다시 그린다");
    let mut s = Streamer::new(Channel::TelegramHtml);
    let mut acc = String::new();
    s.push_into("앞", &mut acc);
    let _ = s.preview();
    s.push_into(" 뒤", &mut acc);
    s.finish_into(&mut acc);
    assert!(s.revised(), "미리보기 뒤에 조각이 더 왔다");
    assert_eq!(s.preview(), "", "끝난 뒤에는 더 그릴 꼬리가 없다");
    let mut s = Streamer::new(Channel::TelegramHtml);
    s.push_into("앞 **굵", &mut acc);
    s.finish_into(&mut acc);
    assert_eq!(s.preview(), "", "미리보기 없이 끝났어도 마찬가지");
}

/// Removes every ` style="…"` attribute — what is left of email output must be the browser output.
/// ` style="…"` 속성을 모두 걷는다 — 메일 출력에서 걷고 남은 것은 브라우저 출력과 같아야 한다.
fn without_styles(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(at) = rest.find(" style=\"") {
        out.push_str(&rest[..at]);
        let value = &rest[at + " style=\"".len()..];
        rest = &value[value.find('"').expect("닫는 따옴표") + 1..];
    }
    out.push_str(rest);
    out
}

/// **The email channel only adds inline styles to the browser output.** Mail clients drop `<style>`,
/// so a table with no borders read as words run together (a downstream app pasting answers into mail
/// replies). With the styles removed it must equal `html`, and an aligned cell must still carry one
/// `style` — with two, the browser drops the second.
/// **메일 채널은 브라우저 출력에 인라인 스타일만 더한다.** 메일 클라이언트는 `<style>` 을 버려서
/// 테두리 없는 표가 칸이 붙은 글자로 읽혔다(메일 답장에 붙여 본 하류 앱). 스타일을 걷으면 `html`
/// 과 같아야 하고, 정렬 칸에도 `style` 은 하나뿐이어야 한다 — 둘이면 브라우저가 뒤의 것을 버린다.
#[test]
fn email_html_is_html_plus_inline_styles() {
    let input = "## 제목\n\n문단 **굵게** [링크](https://a.test) ![그림](https://a.test/p.png)\n\n- 하나\n- 둘\n\n> 인용\n\n```ts\nconst x = 1;\n```\n\n| a | b | c |\n|:--|--:|:-:|\n| 1 | 2 | 3 |\n";
    let email = one(input, Channel::EmailHtml);
    assert_eq!(without_styles(&email), without_styles(&one(input, Channel::Html)));

    const CELL: &str = "border:1px solid #d0d7de;padding:4px 8px";
    assert!(email.contains("<table style=\"border-collapse:collapse\">"), "{email}");
    assert!(email.contains(&format!("<th style=\"{CELL}\">a</th>")), "{email}");
    assert!(email.contains(&format!("<td style=\"{CELL};text-align:right\">2</td>")), "{email}");
    assert!(email.contains(&format!("<td style=\"{CELL};text-align:center\">3</td>")), "{email}");
    assert!(email.contains("<pre style=\"white-space:pre-wrap\"><code class=\"language-ts\">"), "{email}");
    for tag in email.split('<').filter(|t| !t.starts_with('/')) {
        assert!(tag.matches("style=").count() <= 1, "style 이 둘인 태그: <{tag}");
    }
    // Email is one message, so a limit does not split it. The browser policy options still apply.
    // 메일도 한 통이라 한도를 주어도 나누지 않는다. 브라우저 정책 옵션은 그대로 따른다.
    let long = "가나다 ".repeat(5000);
    assert_eq!(mdwire::render_with(&long, Channel::EmailHtml, mdwire::Options { limit: Some(300), ..Default::default() }).parts.len(), 1);
    let load = mdwire::Options {
        html: mdwire::HtmlOptions { images: mdwire::Images::Load, ..Default::default() },
        ..Default::default()
    };
    assert_eq!(
        mdwire::render_with("![그림](https://a.test/p.png)", Channel::EmailHtml, load).parts,
        vec!["<p><img src=\"https://a.test/p.png\" alt=\"그림\"></p>"]
    );
}

/// The email channel streams like `html` too: the accumulated output plus `close_open` is always
/// balanced, and the whole stream equals converting at once.
/// 메일 채널도 `html` 처럼 스트리밍 누적본에 `close_open` 을 붙이면 균형이 맞고, 다 흘리면 한 번에 변환한 것과 같다.
#[test]
fn email_html_streams_like_html() {
    let input = "문단 **굵게**\n\n```rs\nfn x() {}\n```\n\n| a | b |\n|---|--:|\n| 1 | 2 |\n";
    let mut s = Streamer::new(Channel::EmailHtml);
    let mut acc = String::new();
    for ch in input.chars() {
        s.push_into(ch.encode_utf8(&mut [0; 4]), &mut acc);
        let mut snap = acc.clone();
        s.close_open(&mut snap);
        assert!(balanced_html(&snap), "균형이 깨진 스냅숏: {snap}");
    }
    s.finish_into(&mut acc);
    assert_eq!(acc, render(input, Channel::EmailHtml).join(""));
}

/// Models write `&lt;name&gt;` to keep `<name>` from being read as a tag. Channels that do not read Markdown again
/// get the character; Markdown channels get the reference as written.
/// 모델은 `<이름>` 이 태그로 읽힐까 봐 `&lt;이름&gt;` 로 쓴다. 마크다운을 다시 읽지 않는 채널에는 글자로, 마크다운
/// 채널에는 쓴 그대로 낸다.
#[test]
fn entity_references_become_characters() {
    let input = "&lt;이름&gt; AT&amp;T &quot;q&quot; it&#39;s it&#x27;s it&apos;s 가&nbsp;나";
    assert_eq!(tg(input), "&lt;이름&gt; AT&amp;T \"q\" it's it's it's 가\u{a0}나");
    assert_eq!(one(input, Channel::Plain), "<이름> AT&T \"q\" it's it's it's 가\u{a0}나");
    assert_eq!(one(input, Channel::Html), "<p>&lt;이름&gt; AT&amp;T \"q\" it's it's it's 가\u{a0}나</p>");
    for channel in [Channel::SlackMarkdown, Channel::GithubMarkdown, Channel::NotionMarkdown, Channel::ObsidianMarkdown] {
        assert_eq!(one(input, channel), input, "{channel:?}");
    }
    // Once only, and never inside code.
    // 한 번만 풀고, 코드 안은 풀지 않는다.
    assert_eq!(tg("&amp;lt; `&lt;`"), "&amp;lt; <code>&amp;lt;</code>");
    assert_eq!(tg("```\n&lt;\n```"), "<pre>&amp;lt;</pre>");
    // Not on the list, not a reference, or a control character: left as written.
    // 목록에 없는 이름, 참조가 아닌 것, 제어 문자는 쓴 그대로다.
    for s in ["&copy;", "&LT;", "&lt", "&#;", "&#x;", "&#12345678;", "&#x1234567;", "&#xD800;", "&#0;", "&#10;", "R&D; a & b"] {
        assert_eq!(one(s, Channel::Plain), s);
    }
}

/// A decoded character is text, never markup.
/// 푼 글자는 글이지 구문이 아니다.
#[test]
fn a_decoded_character_is_not_syntax() {
    assert_eq!(tg("&#42;&#42;별&#42;&#42; &lt;br&gt; &#96;x&#96;"), "**별** &lt;br&gt; `x`");
    assert_eq!(tg("&gt; 인용 아님"), "&gt; 인용 아님");
    assert_eq!(one("&gt; 인용 아님", Channel::SlackMrkdwn), "\u{200b}&gt; 인용 아님");
    assert_eq!(one("&#42;별&#42;", Channel::SlackMrkdwn), one("\\*별\\*", Channel::SlackMrkdwn));
    assert_eq!(one("&#96;x&#96;", Channel::SlackMrkdwn), "ˋxˋ");
    assert_eq!(one("&lt;script&gt;x&lt;/script&gt;", Channel::Html), "<p>&lt;script&gt;x&lt;/script&gt;</p>");
}

/// A link keeps its query, and the scheme is checked after decoding.
/// 링크는 쿼리를 잃지 않고, 스킴은 푼 뒤에 본다.
#[test]
fn entity_references_in_links() {
    assert_eq!(tg("[A&amp;B](https://a.test/?a=1&amp;b=2)"), "<a href=\"https://a.test/?a=1&amp;b=2\">A&amp;B</a>");
    assert_eq!(tg("<https://a.test/?a=1&amp;b=2|A&amp;B>"), "<a href=\"https://a.test/?a=1&amp;b=2\">A&amp;B</a>");
    // CommonMark reads no references in a bare autolink.
    // CommonMark 는 텍스트 없는 오토링크에서 참조를 읽지 않는다.
    assert_eq!(one("<https://a.test/?a=1&amp;b=2>", Channel::Plain), "https://a.test/?a=1&amp;b=2");
    assert_eq!(one("[x](javascript&#58;alert(1))", Channel::Html), one("[x](javascript:alert(1))", Channel::Html));
}

/// Parentheses that balance before the next space are part of the address, as in CommonMark. Without that a
/// Wikipedia link opens another page, and the rest of the address is read as Markdown.
/// 다음 공백 전에 짝이 맞는 괄호는 주소의 일부다 — CommonMark 와 같다. 아니면 위키백과 링크가 다른 페이지로 가고,
/// 잘린 나머지는 마크다운으로 읽힌다.
#[test]
fn balanced_parens_belong_to_the_link_address() {
    let link = |url: &str| format!("<a href=\"{url}\">y</a>");
    for url in ["https://a.test/b_(c)", "https://a.test/A_(B_(C))", "https://a.test/A_(B)_and_C_(D)", "https://a.test/(a)/(b)?c=(1)"] {
        assert_eq!(tg(&format!("[y]({url}) 끝")), format!("{} 끝", link(url)));
        assert_eq!(tg(&format!("![y]({url})")), link(url));
        assert_eq!(tg(&format!("(참고: [y]({url}))")), format!("(참고: {})", link(url)));
        assert_eq!(tg(&format!("[y]({url})[y]({url})")), link(url).repeat(2));
        for channel in [Channel::SlackMarkdown, Channel::GithubMarkdown, Channel::NotionMarkdown, Channel::ObsidianMarkdown] {
            let s = format!("[y]({url}) 끝");
            assert_eq!(one(&s, channel), s, "{channel:?}");
        }
    }
    assert_eq!(tg("(참고: [y](https://a.test/b))"), "(참고: <a href=\"https://a.test/b\">y</a>)");
}

/// `\(` and `\)` do not count. Channels that read Markdown again get the backslash, the others get the address.
/// `\(` 와 `\)` 는 세지 않는다. 마크다운을 다시 읽는 채널에는 역슬래시째, 나머지에는 주소만 간다.
#[test]
fn escaped_parens_in_a_link_address() {
    assert_eq!(tg("[y](https://a.test/b_\\(c\\)) 끝"), "<a href=\"https://a.test/b_(c)\">y</a> 끝");
    assert_eq!(tg("[y](https://a.test/b\\)c) 끝"), "<a href=\"https://a.test/b)c\">y</a> 끝");
    assert_eq!(tg("[y](https://a.test/b\\\\(c)) 끝"), "<a href=\"https://a.test/b\\\\(c)\">y</a> 끝");
    assert_eq!(one("[y](https://a.test/b_\\(c\\)) 끝", Channel::GithubMarkdown), "[y](https://a.test/b_\\(c\\)) 끝");
}

/// Without a balancing `)` before the space the address ends at the first `)`, so what was a link stays one and
/// the text after it is not swallowed.
/// 공백 전에 짝이 맞는 `)` 가 없으면 첫 `)` 에서 끝난다 — 링크였던 것은 링크로 남고, 뒤의 글을 삼키지 않는다.
#[test]
fn unbalanced_parens_end_the_address_at_the_first_close() {
    let a = "<a href=\"https://a.test/b_(c\">y</a>";
    assert_eq!(tg("[y](https://a.test/b_(c) 뒤 글 (괄호) 더"), format!("{a} 뒤 글 (괄호) 더"));
    assert_eq!(tg("[y](https://a.test/b_(c)를 보면 (참고)"), format!("{a}를 보면 (참고)"));
    assert_eq!(tg("[y](https://a.test/b_(c)"), a);
    assert_eq!(tg("[y](C:\\dir\\) 끝"), "<a href=\"C:\\dir\\\">y</a> 끝");
}

/// Pairs nest up to 32 deep; deeper ones count as unbalanced. A long word of cut links stays linear while
/// streaming, and streaming agrees with the whole document.
/// 짝은 32겹까지 센다. 더 깊으면 짝이 안 맞는 것이다. 잘린 링크가 이어진 긴 낱말도 스트리밍이 선형이고, 완성본과
/// 같다.
#[test]
fn deep_and_repeated_parens_in_addresses() {
    let nested = |n: usize| format!("{}{}", "(".repeat(n), ")".repeat(n));
    assert_eq!(tg(&format!("[y](u{}) 끝", nested(32))), format!("<a href=\"u{}\">y</a> 끝", nested(32)));
    assert_eq!(tg(&format!("[y](u{}) 끝", nested(33))), format!("<a href=\"u{}\">y</a>{} 끝", "(".repeat(33), ")".repeat(33)));
    let flat = "(a)".repeat(100);
    assert_eq!(tg(&format!("[y](u{flat})")), format!("<a href=\"u{flat}\">y</a>"));

    // Streaming does not split, so the whole document is rendered without a limit too.
    // 스트리밍은 나누지 않으니 완성본도 한도 없이 낸다.
    let whole = mdwire::Options { limit: Some(usize::MAX), ..Default::default() };
    for (piece, n) in [("[a](x_(1)", 60), ("[a](x_(1)", 20_000), ("[a](((", 20_000), ("(", 33), ("[a](\\)(", 40)] {
        for tail in [" 끝", ") 끝", ")) [b](c_(d)) 끝"] {
            let s = format!("{}{tail}", piece.repeat(n));
            let want = mdwire::render_with(&s, Channel::Plain, whole.clone()).parts.join("");
            for size in [1, 7, s.len()] {
                let mut st = Streamer::new(Channel::Plain);
                let mut got = String::new();
                for chunk in s.chars().collect::<Vec<_>>().chunks(size) {
                    st.push_into(&chunk.iter().collect::<String>(), &mut got);
                }
                st.finish_into(&mut got);
                assert!(got == want, "{piece:?} x {n} {tail:?} · 조각 {size}");
            }
        }
    }
}

/// A blocked scheme stays text however its parentheses are written.
/// 막힌 스킴은 괄호를 어떻게 쓰든 글자로 남는다.
#[test]
fn a_blocked_scheme_with_parens_stays_text() {
    for s in ["[x](javascript:alert(1))", "[x](javascript:alert\\(1\\))", "[x](javascript&#58;alert(1))", "![x](javascript:alert(1))"] {
        assert_eq!(one(s, Channel::Html), "<p>x (javascript:alert(1))</p>", "{s}");
    }
    assert_eq!(one("[x](javascript:alert(1)//(", Channel::Html), "<p>x (javascript:alert(1)//(</p>");
    assert_eq!(one("[x](https://a.test/(\"onclick=alert(1))\")", Channel::Html).matches("onclick=").count(), 1);
    assert!(!one("[x](https://a.test/(\"onclick=alert(1)))", Channel::Html).contains("\"onclick"));
}

/// Streaming waits only as long as the address can still change: a plain address goes out at its `)`, one with
/// parentheses at the balancing `)` or once the text after the next space is not a title.
/// 스트리밍은 주소가 아직 바뀔 수 있는 동안만 기다린다 — 괄호 없는 주소는 `)` 에서, 괄호 든 주소는 짝이 맞는 `)`
/// 에서, 또는 다음 공백 뒤의 글이 제목이 아닐 때 나간다.
#[test]
fn streaming_waits_for_balanced_parens_only() {
    let out = |s: &str| {
        let mut st = Streamer::new(Channel::TelegramHtml);
        let mut got = String::new();
        st.push_into(s, &mut got);
        got
    };
    assert_eq!(out("[y](https://a.test/b)"), "<a href=\"https://a.test/b\">y</a>");
    assert_eq!(out("[y](https://a.test/b_(c)"), "");
    assert_eq!(out("[y](https://a.test/b_(c))"), "<a href=\"https://a.test/b_(c)\">y</a>");
    assert_eq!(out("[y](https://a.test/b_(c) "), "");
    assert_eq!(out("[y](https://a.test/b_(c) 뒤"), "<a href=\"https://a.test/b_(c\">y</a> 뒤");
}

/// Angle brackets are not part of the address. The address may hold spaces and any parenthesis, as in CommonMark.
/// 꺾쇠는 주소가 아니다. 주소 안에 공백과, 짝이 안 맞는 것까지 어떤 괄호든 올 수 있다 — CommonMark 와 같다.
#[test]
fn angle_brackets_are_not_part_of_the_link_address() {
    let link = |url: &str| format!("<a href=\"{url}\">y</a> 끝");
    assert_eq!(tg("[y](<https://a.test/b>) 끝"), link("https://a.test/b"));
    assert_eq!(tg("[y](<https://a.test/b c>) 끝"), link("https://a.test/b%20c"));
    assert_eq!(tg("[y](<https://a.test/b)c>) 끝"), link("https://a.test/b)c"));
    assert_eq!(tg("[y](<https://a.test/\\<b\\>>) 끝"), link("https://a.test/&lt;b&gt;"));
    assert_eq!(tg("[y]( <https://a.test/b> \"제목\" ) 끝"), link("https://a.test/b"));
    assert_eq!(one("[y](<https://a.test/b>)", Channel::SlackMrkdwn), "<https://a.test/b|y>");
    assert_eq!(one("[y](<https://a.test/b>)", Channel::Plain), "y (https://a.test/b)");
    assert_eq!(one("[y](<https://a.test/b>)", Channel::Html), "<p><a href=\"https://a.test/b\">y</a></p>");
}

/// A title is dropped where the channel has no place for one. Channels that read Markdown again get it as written.
/// 제목은 둘 자리가 없는 채널에서 뺀다. 마크다운을 다시 읽는 채널에는 쓴 그대로 간다.
#[test]
fn link_titles_are_dropped() {
    let b = "<a href=\"https://a.test/b\">y</a> 끝";
    for title in ["\"제목\"", "'제목'", "(제목)", "\"a \\\" ) b\"", "\"*별* `코드` <b>\"", "\"\""] {
        assert_eq!(tg(&format!("[y](https://a.test/b {title}) 끝")), b, "{title}");
        assert_eq!(tg(&format!("![y](<https://a.test/b>  {title} ) 끝")), b, "{title}");
        for channel in [Channel::SlackMarkdown, Channel::GithubMarkdown, Channel::NotionMarkdown, Channel::ObsidianMarkdown] {
            for s in [format!("[y](https://a.test/b {title}) 끝"), format!("[y](<https://a.test/b c> {title}) 끝")] {
                assert_eq!(one(&s, channel), s, "{channel:?}");
            }
        }
    }
    assert_eq!(tg("[y](https://a.test/b_(c) \"제목\")"), "<a href=\"https://a.test/b_(c)\">y</a>");
}

/// Text that does not fit the form is read as before, so what was a link stays one.
/// 꼴에 안 맞으면 전처럼 읽는다 — 링크였던 것은 링크로 남는다.
#[test]
fn malformed_angle_brackets_and_titles_are_read_as_before() {
    assert_eq!(tg("[y](<https://a.test/b) 끝"), "<a href=\"&lt;https://a.test/b\">y</a> 끝");
    assert_eq!(tg("[y](<https://a.test/b>c) 끝"), "<a href=\"&lt;https://a.test/b&gt;c\">y</a> 끝");
    assert_eq!(tg("[y](https://a.test/b \"제목) 끝"), "<a href=\"https://a.test/b &quot;제목\">y</a> 끝");
    assert_eq!(tg("[y](https://a.test/b 'a' b) 끝"), "<a href=\"https://a.test/b 'a' b\">y</a> 끝");
    assert_eq!(tg("[y](https://a.test/b c) 끝"), "<a href=\"https://a.test/b c\">y</a> 끝");
}

/// The scheme is checked on the address alone, so angle brackets or a title cannot hide a blocked one.
/// 스킴은 주소만 놓고 본다 — 꺾쇠나 제목으로 막힌 스킴을 숨길 수 없다.
#[test]
fn a_blocked_scheme_stays_text_with_angle_brackets_or_a_title() {
    for s in ["[x](<javascript:alert(1)>)", "[x](javascript:alert(1) \"t\")", "[x](<javascript&#58;alert(1)> 't')", "![x](<javascript:alert(1)>)"] {
        assert_eq!(one(s, Channel::Html), "<p>x (javascript:alert(1))</p>", "{s}");
    }
    assert!(!one("[x](<https://a.test/\" onclick=alert(1)>)", Channel::Html).contains("\" onclick"));
}

/// A `[` inside a comment opens no link, so the comment is removed whole.
/// 주석 안의 `[` 는 링크를 열지 않는다 — 주석은 통째로 빠진다.
#[test]
fn a_link_opener_inside_a_comment_stays_hidden() {
    assert_eq!(one("앞 <!--[a](u--><https://a) 뒤", Channel::Plain), "앞 <https://a) 뒤");
    assert_eq!(one("앞 <!--[a](u--><https://a)", Channel::Plain), "앞 <https://a)");
    assert_eq!(one("앞 <!-- [비밀 --><b x](u) c> 뒤", Channel::Plain), "앞  뒤");
}

/// Streaming holds the whole link until the angle bracket or the title closes, and agrees with the whole
/// document at every chunk size.
/// 스트리밍은 꺾쇠나 제목이 닫힐 때까지 링크를 통째로 붙들고, 조각 크기와 상관없이 완성본과 같다.
#[test]
fn streaming_waits_for_angle_brackets_and_titles() {
    let out = |s: &str| {
        let mut st = Streamer::new(Channel::TelegramHtml);
        let mut got = String::new();
        st.push_into(s, &mut got);
        got
    };
    assert_eq!(out("[y](<https://a.test/b)"), "");
    assert_eq!(out("[y](<https://a.test/b>)"), "<a href=\"https://a.test/b\">y</a>");
    assert_eq!(out("[y](https://a.test/b \"a) b"), "");
    assert_eq!(out("[y](https://a.test/b \"a) b\")"), "<a href=\"https://a.test/b\">y</a>");

    let whole = mdwire::Options { limit: Some(usize::MAX), ..Default::default() };
    for (piece, n) in [
        ("[a](<https://a.test/b)c> \"t\") ", 3),
        ("[a](<https://a.test)<b>x</b> ", 3),
        ("[a <b x](u) c> ", 3),
        ("<!--[a](u--><https://a) ", 3),
        ("[a](u \"x) ", 20_000),
        ("[a](u 'x) [a](u \"", 20_000),
        ("[a](<u) ", 20_000),
        ("[a](u (x ", 20_000),
        ("[a](<u", 2_000),
        ("[a](u<b x ", 2_000),
    ] {
        for tail in ["끝", ") 끝", "\") [b](<c d>) 끝", ">) 끝"] {
            let s = format!("{}{tail}", piece.repeat(n));
            for channel in [Channel::Plain, Channel::GithubMarkdown] {
                let want = mdwire::render_with(&s, channel, whole.clone()).parts.join("");
                for size in [1, 7, s.len()] {
                    let mut st = Streamer::new(channel);
                    let mut got = String::new();
                    for chunk in s.chars().collect::<Vec<_>>().chunks(size) {
                        st.push_into(&chunk.iter().collect::<String>(), &mut got);
                    }
                    st.finish_into(&mut got);
                    assert!(got == want, "{piece:?} x {n} {tail:?} · {channel:?} · 조각 {size}");
                }
            }
        }
    }
}

/// Markdown channels keep `\&`; without the backslash their renderer turns `&copy;` into `©`.
/// 마크다운 채널은 `\&` 를 지킨다. 역슬래시를 벗기면 그쪽 렌더러가 `&copy;` 를 `©` 로 바꾼다.
#[test]
fn an_escaped_ampersand_stays_escaped() {
    for channel in [Channel::SlackMarkdown, Channel::GithubMarkdown, Channel::NotionMarkdown, Channel::ObsidianMarkdown] {
        assert_eq!(one("\\&copy;", channel), "\\&copy;", "{channel:?}");
    }
    assert_eq!(tg("\\&lt;"), "&amp;lt;");
    assert_eq!(one("\\&lt;", Channel::Plain), "&lt;");
}

/// A reference cut by a chunk is held, and prose with a plain `&` is not.
/// 조각에 갈린 참조는 붙들고, 그냥 쓴 `&` 는 붙들지 않는다.
#[test]
fn a_reference_split_across_chunks_is_held() {
    let mut s = Streamer::new(Channel::TelegramHtml);
    let mut out = String::new();
    for (chunk, want) in [("가&", "가"), ("l", "가"), ("t", "가"), (";나", "가&lt;나"), ("&T", "가&lt;나&amp;T"), ("&#x1", "가&lt;나&amp;T")] {
        s.push_into(chunk, &mut out);
        assert_eq!(out, want, "{chunk}");
    }
    s.finish_into(&mut out);
    assert_eq!(out, "가&lt;나&amp;T&amp;#x1");
}
