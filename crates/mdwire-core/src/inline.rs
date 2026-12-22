//! 인라인 파서 — 강조의 짝을 맞춘다.
//!
//! **이 파일이 이 라이브러리의 이유다.** 정규식 변환기가 못 하는 일이 여기 있다.
//!
//! 규칙은 셋이다.
//!
//! 1. **같은 종류가 열려 있고 앞이 공백이 아니면 닫는다.** 줄 첫머리의 `**` 는 앞이
//!    줄바꿈이라 닫기가 될 수 없다. 정규식이 이걸 못 해서 뒤의 `**` 와 잘못 짝짓고,
//!    강조 범위가 뒤집혔다(`DESIGN.md`).
//! 2. **이미 열린 것과 같은 종류를 또 열려고 하면 버린다.** 겹쳐 열 이유가 없고,
//!    이 자리에서 "닫기"로 읽는 순간 범위가 뒤집힌다.
//! 3. **블록이 끝나면 열린 것을 닫는다**(`SPEC.md` 6절). 단, 양쪽이 다 공백이라
//!    추측으로 연 것은 글자로 되돌린다 — `2 ** 3` 을 굵게 만들지 않으려는 것이다.
//!
//! # 스트리밍
//!
//! 출력은 `out` 에 붙여 나가되, **열린 마커가 있으면 그 자리부터는 내보내지 않는다**
//! ([`Inline::safe_len`]). 여는 마크업은 짝이 맞는 순간 그 자리에 끼워 넣는다.
//! 그래서 조각 경계에 걸린 강조가 반쪽으로 나가는 일이 없다.

use crate::block::escaped;
use crate::vocab::{Emph, Vocab, INLINE_TAGS};
use crate::Repairs;

#[derive(Clone)]
struct Open {
    emph: Emph,
    /// `out` 안에서 여는 마크업이 들어갈 자리.
    at: usize,
    /// 마커 길이. 코드 스팬은 백틱 런의 길이를 그대로 쓴다(닫을 때 같아야 한다).
    run: usize,
    ch: char,
    /// 추측으로 열었는가. 안 닫히면 글자로 되돌리거나 버린다.
    guess: bool,
    /// 이 마커 앞이 공백(또는 블록 시작)이었는가.
    ///
    /// 추측이 빗나갔을 때 **되돌릴지 버릴지**를 이 값이 가른다. `2 ** 3` 처럼 앞이
    /// 공백이면 원래 글자였으므로 되돌리고, `…온다*` 처럼 앞이 글자면 짝 잃은 닫는
    /// 마커이므로 버린다 — 되돌려 놓으면 출력에 마커가 남는다.
    after_space: bool,
    /// 여는 마커 바로 앞의 원문 글자. GitHub 이 이 짝을 강조로 읽는지 가를 때 쓴다.
    before: Option<char>,
    /// 더 긴 런(`***`)을 쪼갠 조각인가. 안 닫히면 버리지 않고 글자로 되돌린다 — 원래 한
    /// 덩어리의 글자였다(마스킹 번호 `4***-…`).
    split: bool,
    /// **여는 쪽이 막힌 마커**인가 — 앞이 글자이고 뒤가 구두점이라 CommonMark 가 열지 않는 자리
    /// (`값**(합계)**를`). 열린 줄 번호를 든다. 같은 줄에서 거울 모양으로 닫는 마커가 오면 짝을 맺는다.
    hemmed: Option<u32>,
    /// 열린 줄 번호. 안 닫힌 코드 스팬을 되돌려 다시 읽을 때 줄 번호를 여기로 되감는다 —
    /// 블록 층은 줄마다 `end_line` 을 이미 불렀고, 되돌린 내용은 그 줄들을 다시 지난다.
    line: u32,
}

#[derive(Clone)]
pub(crate) struct Inline {
    /// 링크·이미지 라벨의 재귀 깊이. 외부 입력이 호출 스택을 다 쓰지 못하게 제한한다.
    target_depth: u8,
    /// 실제로 내보낼 `<a>` 안의 라벨을 렌더하는가. `<a>` 안에 `<a>`를 만들 수 없다.
    in_anchor: bool,
    /// `[`가 든 줄의 대괄호·주소 색인([`index_links`]). 비우기만 하고 재사용한다.
    links: Vec<(usize, usize)>,
    open: Vec<Open>,
    /// 지금 몇 번째 줄인가. 막힌 여는 마커는 같은 줄에서만 짝을 맺는다.
    line: u32,
    /// 줄을 넘어온 직전 글자. 블록 안에서 줄이 바뀌면 `'\n'` 이다.
    /// 이 값이 있어야 **줄 첫머리의 마커가 닫기가 아니라는 판정**이 선다.
    prev: Option<char>,
    /// 링크 텍스트를 렌더할 때만 쓰는 버퍼. 재사용해서 할당을 아낀다.
    scratch: String,
    /// 지금 열려 있는 코드 스팬의 **날것 내용**.
    ///
    /// 블록이 끝나도록 닫는 런이 안 오면 그 백틱은 코드가 아니라 글자였다는 뜻이다.
    /// 그때 삼킨 내용을 도로 꺼내 다시 읽으려고 들고 있는다. 코드 스팬은 겹쳐 열리지
    /// 않아서 하나면 충분하고, 비우기만 하고 버리지 않아 할당이 다시 들지 않는다.
    ///
    /// `Vec<char>` 인 것은 다시 읽을 때 `render` 에 그대로 넘기기 위해서다 — `String`
    /// 으로 두면 되돌릴 때마다 글자 벡터를 새로 만들어야 한다.
    code_src: Vec<char>,
    /// 정규화가 고친 것. 블록이 끝날 때 닫은 강조, 글자로 되돌린 코드 스팬, 버린 마커.
    pub repairs: Repairs,
    /// 지금 닫는 마커 바로 뒤의 원문 글자. 짝이 맞아 닫을 때만 뜻이 있다.
    after_close: Option<char>,
    /// 표 칸 안을 렌더하는가. 칸 안에서는 줄을 바꿀 수 없다 — 바꾸면 표의 행이 갈린다.
    pub in_cell: bool,
    /// 태그뿐인 줄이라 벗긴 인라인 여는 태그들. 그 짝인 닫는 태그도 벗긴다(GitHub).
    stripped_tags: Vec<u8>,
    /// 미리보기 복제본이다 — 블록이 끝날 때 안 닫힌 코드 스팬을 글자로 되돌리지 않고 닫는다.
    /// 되돌리면 여는 백틱이 비친다. 닫는 백틱을 입력으로 흘려 넣으면 붙들린 꼬리(`` ` ``)와
    /// 합쳐지거나 새 줄 첫머리로 읽혀서, 인라인 층에서 직접 닫는다.
    pub preview: bool,
    /// 노션에서 강조를 줄마다 감쌀 때 범위를 옮겨 두는 버퍼([`wrap_per_line`]). 재사용한다.
    wrap: String,
    /// 블록 층이 줄 전체를 굵게 감쌌다(헤딩 구문이 없는 채널의 헤딩). 블록이 끝나면 내린다.
    pub bold_line: bool,
    /// `mrkdwn` 에서 마지막으로 닫은 강조의 닫는 마커 글자([`Inline::mrkdwn_bounds`]).
    last_close: Option<char>,
    /// 링크 라벨을 그리는 복제본에게 바깥에서 열려 있던 `mrkdwn` 마커(`*` `_` `~` 비트,
    /// [`marker_bit`]). 라벨은 자기 인라인 상태로 그려서, 이게 없으면 바깥 굵게를 모른다.
    enclosing: u8,
}

impl Inline {
    pub fn new() -> Self {
        Self {
            target_depth: 0,
            in_anchor: false,
            links: Vec::new(),
            open: Vec::new(),
            line: 0,
            prev: None,
            scratch: String::new(),
            code_src: Vec::new(),
            repairs: Repairs::default(),
            after_close: None,
            in_cell: false,
            stripped_tags: Vec::new(),
            wrap: String::new(),
            preview: false,
            bold_line: false,
            last_close: None,
            enclosing: 0,
        }
    }

    /// 블록 경계. 인라인 상태는 블록을 넘지 않는다.
    pub fn reset(&mut self) {
        self.open.clear();
        self.prev = None;
        self.stripped_tags.clear();
        self.bold_line = false;
        self.last_close = None;
    }

    /// 본문 글자 여럿을 적는다. 앞뒤 글자는 이 글 안에서 본다 — 오토링크 라벨처럼 따로 쓰는 글이다.
    fn text_chars(&mut self, s: &[char], out: &mut String, v: &Vocab) {
        for (k, &c) in s.iter().enumerate() {
            if v.is_mrkdwn() {
                let prev = if k == 0 { out.chars().next_back() } else { Some(s[k - 1]) };
                self.text_char_after(c, prev, s.get(k + 1).copied(), out, v);
            } else {
                self.text_char_after(c, None, None, out, v);
            }
        }
    }

    /// 지금 `mrkdwn` 마커 `c` 로 그리는 강조 안인가 — 바깥 라벨, 굵은 줄, 열린 마커 어디서든.
    /// 그 안에서는 글자로 쓴 같은 마커가 닫는 쪽으로 읽힐 수 있다([`mrkdwn_alike`]).
    fn inside(&self, c: char, v: &Vocab) -> bool {
        self.enclosing & marker_bit(c) != 0
            || (c == '*' && self.bold_line)
            || self.open.iter().any(|o| v.open(o.emph).starts_with(c))
    }

    /// 글자 하나를 본문으로 적는다. `prev`·`next` 는 원문에서 바로 앞뒤 글자다 — `out` 은 스트리밍 중에
    /// 앞이 내보내져 비어 있을 수 있어서, 앞뒤 글자로 갈리는 판단은 원문으로 한다. `mrkdwn` 만 본다.
    ///
    /// **`mrkdwn` 에는 이스케이프가 없다.** 글자로 쓴 `*` `_` `~` 가 마커로 읽힐 수 있는 자리에서는 모양이
    /// 닮은 글자로 쓴다([`mrkdwn_alike`]). 글자 백틱은 앞이 백틱이면 U+200B 로 뗀다 — 런이 되면 코드 블록을
    /// 연다. 슬랙에서 재지는 않았다.
    fn text_char_after(&mut self, c: char, prev: Option<char>, next: Option<char>, out: &mut String, v: &Vocab) {
        if v.is_mrkdwn() {
            let inside = matches!(c, '*' | '_' | '~') && self.inside(c, v);
            if let Some(a) = mrkdwn_alike(c, prev, next, inside) {
                self.repairs.escaped_char += 1;
                out.push(a);
                return;
            }
            if c == '`' {
                if prev == Some('`') || out.ends_with('`') {
                    out.push(ZERO_WIDTH_SPACE);
                }
                out.push('`');
                return;
            }
        }
        if v.escapes(c) {
            self.repairs.escaped_char += 1;
        }
        v.escape_char(c, out);
    }

    /// Slack `mrkdwn` writes a quote as a line that starts with `&gt;`, so a literal `>` there (`\>`, `&gt;`)
    /// would open the quote the author avoided. U+200B in front moves it off the line start. Not measured
    /// in Slack.
    ///
    /// **줄 첫머리의 글자 `>` 는 인용이 아니다.** 슬랙 `mrkdwn` 은 인용을 `&gt;` 로 시작하는 줄로 적어서,
    /// 글자로 쓴 `>`(`\>`, `&gt;`)를 그대로 내면 저자가 막은 인용이 열린다. U+200B 를 앞에 두어 줄
    /// 첫머리에서 뗀다. 슬랙에서 재지는 않았다.
    fn keep_off_line_start(&self, c: char, prev: Option<char>, out: &mut String, v: &Vocab) {
        if c == '>' && v.is_mrkdwn() && prev.is_none_or(|p| p == '\n') {
            out.push(ZERO_WIDTH_SPACE);
        }
    }

    /// 마커 글자 런을 본문 글자로 적는다. 글자마다 앞뒤를 따로 본다 — 런 안의 둘째 글자는 앞이 마커라
    /// 여는 자리일 수 있다(`MY__VAR` 의 둘째 `_`).
    fn text_run(&mut self, c: char, run: usize, prev: Option<char>, next: Option<char>, out: &mut String, v: &Vocab) {
        for k in 0..run {
            let p = if k == 0 { prev } else { Some(c) };
            let n = if k + 1 < run { Some(c) } else { next };
            self.text_char_after(c, p, n, out, v);
        }
    }

    /// 지금 `out` 에서 **내보내도 안전한 길이**. 열린 마커가 있으면 그 앞까지다.
    pub fn safe_len(&self, out_len: usize) -> usize {
        self.open.first().map_or(out_len, |o| o.at)
    }

    /// 앞쪽 `n` 바이트를 내보냈다. 기억하고 있던 자리를 당긴다.
    pub fn shift(&mut self, n: usize) {
        for o in &mut self.open {
            o.at -= n;
        }
    }

    /// 줄 하나가 끝났다. 다음 줄의 첫 글자에게 앞 글자는 줄바꿈이다.
    pub fn end_line(&mut self) {
        self.line += 1;
        self.prev = Some('\n');
    }

    /// 블록 층이 `out` 에 바로 쓴 글자를 코드 스팬 내용에도 남긴다.
    ///
    /// **줄 사이의 구분자는 `render` 를 거치지 않는다.** 줄바꿈·인용 접두사·이어지는
    /// 항목의 들여쓰기는 블록 층이 `out` 에 직접 쓴다. 코드 스팬이 열려 있는 동안
    /// 그것을 안 남겨 두면, 되돌려 다시 읽을 때 두 줄이 한 줄로 붙는다.
    pub fn note_raw(&mut self, s: &str) {
        if self.open.last().is_some_and(|o| o.emph == Emph::Code) {
            self.code_src.extend(s.chars());
        }
    }

    /// 블록 접두사(`- `, `> ` 따위)를 건너뛴 뒤의 앞 글자를 세운다.
    /// 마커가 줄 첫머리에 왔다는 판정이 이 값으로 선다.
    pub fn set_prev(&mut self, c: Option<char>) {
        self.prev = c;
    }

    pub fn is_open(&self) -> bool {
        !self.open.is_empty()
    }

    /// 인라인을 렌더한다.
    ///
    /// 한 줄을 여러 번에 나눠 넣어도 된다 — 스트리밍에서는 그렇게 부른다. 대신
    /// **마커 런이 조각 끝에 걸친 채로 들어오면 안 된다.** 마커는 다음 글자를 봐야
    /// 열기/닫기가 갈리기 때문이고, 그 판단은 호출자(`block::Engine`)가 한다.
    pub fn render(&mut self, line: &[char], out: &mut String, v: &Vocab) {
        let mut i = 0;
        // 대괄호가 없는 산문 경로는 색인하지 않는다. 버퍼는 빌려 와 재사용하고, 끝나면 비워
        // 돌려준다 — 미리보기 복제가 색인을 복사하지 않게.
        let mut links = std::mem::take(&mut self.links);
        let mut indexed = false;
        // 위키링크가 닫히지 않는다고 이미 본 자리. 그 앞에서 시작하는 `[[` 는 같은 꼬리를 다시 훑지 않는다.
        let mut unclosed_until = 0;
        while i < line.len() {
            // 코드 스팬 안에서는 강조 마커가 글자다.
            if let Some(top) = self.open.last() {
                if top.emph == Emph::Code {
                    let run = if line[i] == '`' { run_len(line, i, '`') } else { 0 };
                    if run == top.run {
                        // 닫는 백틱 뒤 글자다 — `mrkdwn` 은 코드 스팬도 글자에 붙으면 뗀다(`mrkdwn_bounds`).
                        self.after_close = line.get(i + run).copied();
                        self.close_at(self.open.len() - 1, out, v);
                        i += run;
                    } else {
                        // **안 맞는 백틱 런은 통째로 건너뛴다.** 한 글자씩 넘기면 길이 N+1 인
                        // 런 안에 길이 N 인 런이 들어 있는 꼴이 되어, 그 안쪽에서 잘못 닫는다.
                        // `` ` foo `` bar ` `` 의 내용이 "foo `" 로 잘리던 것이 이것이다.
                        let step = run.max(1);
                        for k in 0..step {
                            v.code_char(line[i + k], out);
                            self.code_src.push(line[i + k]);
                        }
                        i += step;
                    }
                    continue;
                }
            }

            let c = line[i];
            // 되돌린 코드 스팬을 다시 읽을 때만 줄바꿈이 여기 온다 — 되감은 줄을 도로 센다.
            if c == '\n' {
                self.line += 1;
            }

            // 이미지 `![alt](url)`. 대체 글은 링크 텍스트처럼 인라인으로 읽는다.
            if c == '!' && line.get(i + 1) == Some(&'[') {
                if !indexed {
                    index_links(line, &mut links);
                    indexed = true;
                }
                if let Some((text, url_from, url_to)) = find_link(line, i + 1, &links) {
                    self.render_image(&line[text.0..text.1], &line[url_from..url_to], out, v);
                    i = url_to + 1;
                    continue;
                }
            }

            // **옵시디언의 위키링크는 통째로 글자 그대로 낸다**(`Vocab::wikilinks`). 첨부를 붙이는
            // `![[…]]` 는 위의 이미지 자리에서 `!` 가 글자로 나가고 여기로 온다. 스트리밍에서도 `[` 는
            // 짝이 정해질 때까지 블록 층이 붙들어서(`safe_cut`) `]]` 까지 한 번에 들어온다.
            if c == '[' && v.wikilinks() && i >= unclosed_until && line.get(i + 1) == Some(&'[') {
                match wikilink_len(&line[i..]) {
                    Ok(len) => {
                        out.extend(&line[i..i + len]);
                        i += len;
                        continue;
                    }
                    Err(stop) => unclosed_until = i + stop,
                }
            }

            if c == '[' {
                if !indexed {
                    index_links(line, &mut links);
                    indexed = true;
                }
                if let Some((text, url_from, url_to)) = find_link(line, i, &links) {
                    self.render_link(&line[text.0..text.1], &line[url_from..url_to], out, v);
                    i = url_to + 1;
                    continue;
                }
            }

            if c == '<' {
                if let Some(step) = self.angle(line, i, out, v) {
                    i += step;
                    continue;
                }
            }

            // **역슬래시 이스케이프.** `\_` 는 밑줄 한 글자지 강조 마커가 아니다. 안 보면
            // `TEST\_VCLEFT\_FRONT` 가 기울임이 되고 역슬래시까지 출력에 남는다 —
            // 실제 문서에서 그러고 있었다.
            if c == '\\' {
                if let Some(&next) = line.get(i + 1) {
                    if next.is_ascii_punctuation() && v.is_mrkdwn() {
                        let prev = self.prev_char(line, i);
                        self.keep_off_line_start(next, prev, out, v);
                        self.text_char_after(next, prev, line.get(i + 2).copied(), out, v);
                        self.prev = Some(next);
                        i += 2;
                        continue;
                    }
                    if next.is_ascii_punctuation() {
                        v.literal(next, out);
                        self.prev = Some(next);
                        i += 2;
                        continue;
                    }
                }
            }

            if c == '`' {
                let run = run_len(line, i, '`');
                let prev = self.prev_char(line, i);
                self.code_src.clear();
                self.open.push(Open {
                    emph: Emph::Code,
                    at: out.len(),
                    run,
                    ch: '`',
                    guess: false,
                    after_space: prev.is_none_or(char::is_whitespace),
                    before: prev,
                    split: false,
                    hemmed: None,
                    line: self.line,
                });
                i += run;
                continue;
            }

            // An entity reference is one literal character. It never opens or closes markup: `&#42;` is an
            // asterisk, not emphasis.
            // 엔티티 참조는 글자 하나다. 구문이 되지 않는다 — `&#42;` 는 별표지 강조가 아니다.
            if c == '&' && v.decodes_entities() {
                if let Some((ch, len)) = entity(&line[i..]) {
                    let prev = self.prev_char(line, i);
                    self.keep_off_line_start(ch, prev, out, v);
                    if ch == '`' && v.is_mrkdwn() {
                        // Written as in a code span: a real backtick here could join a run and open code.
                        // 코드 스팬 안처럼 쓴다. 진짜 백틱이면 옆 백틱과 런이 되어 코드를 열 수 있다.
                        v.code_char(ch, out);
                    } else {
                        self.text_char_after(ch, prev, line.get(i + len).copied(), out, v);
                    }
                    i += len;
                    continue;
                }
            }

            if !matches!(c, '*' | '_' | '~') {
                // 앞뒤 글자는 `mrkdwn` 만 본다 — 글자마다 부르는 길이라 다른 채널은 안 꺼낸다.
                self.text_char_after(c, None, None, out, v);
                i += 1;
                continue;
            }

            // 런은 통째로 소비한다. `***강조***` 에서 2 개만 집으면 별표 하나가
            // 출력에 남고, 남은 마커는 곧 실패다. 중첩 강조를 살리는 것보다
            // 마커를 안 남기는 것이 먼저다 — 실측에서 중첩 강조는 나오지 않았다.
            let take = run_len(line, i, c);
            // **`***` 는 `**` 와 `*` 다** — 굵게 안에 기울임. 통째로 굵게로 읽으면 기울임을
            // 잃고, `_**x**_` 처럼 따로 적은 것과 답이 달라진다. 열 때는 굵게를 먼저
            // 열고(바깥), 닫을 때는 기울임이 열려 있으면 그것부터 닫는다(안쪽). 나머지
            // 마커는 다음 바퀴에서 자기 자리로 읽힌다.
            let take = if c != '~' && take == 3 {
                if self.open.iter().any(|o| o.emph == Emph::Italic) {
                    1
                } else if self.open.iter().any(|o| o.emph == Emph::Bold) {
                    // 굵게만 열려 있는데 셋이 왔다 — `**닫는 쪽만 셋***`. 통째로 닫는
                    // 마커다. 둘만 집으면 별표 하나가 남는다.
                    3
                } else {
                    2
                }
            } else {
                take
            };
            let emph = match (c, take) {
                ('~', _) => Emph::Strike,
                (_, 1) => Emph::Italic,
                _ => Emph::Bold,
            };
            // 취소선은 `~~` 다. **홀로 선 `~` 는 글자다** — `~40km`, `5~6월` 처럼
            // 한국어에서 물결표는 근사값과 범위에 늘 쓰인다. 이걸 취소선으로 읽으면
            // 물결표가 사라지고 멀쩡한 문장이 통째로 그어진다.
            //
            // `~~` 로 한정해도 잃는 것이 없는 이유는 **그게 문법이기 때문**이다 —
            // GFM 도 슬랙 `markdown_text` 도 취소선을 `~~` 로 적는다. 홀로 선 `~` 를
            // 취소선으로 읽는 것은 레거시 `mrkdwn` 과 MarkdownV2 의 *출력* 규칙이지
            // 입력 문법이 아니다.
            if c == '~' && take < 2 {
                self.text_char_after(c, self.prev_char(line, i), line.get(i + 1).copied(), out, v);
                i += 1;
                continue;
            }

            // **쪼갠 런의 남은 조각은 런 전체의 앞 글자를 본다.** `***` 를 `**` 와 `*` 로 나눠
            // 읽을 때, 남은 `*` 가 제 앞의 별표를 앞 글자로 보면 "구두점 뒤"라 열 수 있는 자리가
            // 된다. 마스킹 번호 `4***-****-****-003*` 의 별표가 진짜 기울임을 열어 `-****-…-003`
            // 이 기울어졌다(실측). CommonMark 도 flanking 은 런 전체로 정한다.
            let start = i - line[..i].iter().rev().take_while(|&&x| x == c).count();
            // 런의 **첫 조각**만 쪼갠 조각으로 친다. 뒤 조각은 앞 조각이 이미 무언가를 닫은 뒤의
            // 나머지일 수 있어서(`*기울임 **굵게***` 의 끝 `**`) 전처럼 버린다.
            let split = start == i && run_len(line, i, c) > take;
            let prev = self.prev_char(line, start);
            let next = line.get(i + take).copied();

            let after_space = prev.is_none_or(char::is_whitespace);
            let same = self.open.iter().rposition(|o| o.emph == emph);

            // **글자 뒤의 `_` 는 열지 못한다**(CommonMark 의 단어 안 `_`). `snake_case` 도
            // `2026-04-29_제목` 도 여기서 글자로 남는다 — 스크립트를 가리지 않는다. 한글 뒤
            // `_` 를 열어 주면 날짜 붙은 파일 이름이 기울임을 열고 블록 끝까지 삼킨다.
            // 대신 **닫는 것은 된다.** `_진료_가` 의 둘째 `_` 는 열린 기울임을 닫는다 —
            // CommonMark 는 못 닫지만, 조사가 붙는 한국어에서는 그게 저자의 뜻이다.
            // **닫는 것은 `_` 로 연 것뿐이다.** `*` 로 연 것까지 닫으면 `2*3 = 6, snake_case` 의
            // 밑줄이 `2*3` 의 별표와 짝을 맺어 `snake*case` 가 되고, 그 사이가 기울어진다.
            let intraword = c == '_' && prev.is_some_and(char::is_alphanumeric);
            if intraword && same.is_none_or(|at| self.open[at].ch != '_') {
                self.text_run(c, take, prev, next, out, v);
                i += take;
                continue;
            }

            let left = can_open(prev, next) && !intraword;
            // 여는 쪽이 막힌 자리인가 — 앞이 글자, 뒤가 구두점(`값**(합계)`).
            let hemmed_here = prev.is_some_and(is_word_char) && next.is_some_and(|n| !n.is_whitespace() && is_punct(n));

            match same {
                // **추측으로 연 것은 닫지 않는다.** 추측은 확정되지 않는다 — 닫아 주면
                // 여는 쪽은 글자로 되돌아가거나 버려지고 닫는 쪽만 사라진다. `underfront.*
                // (4개), minjunkim.*` 의 글롭 별표 둘과 `/* 주석 */` 이 그렇게 사라졌다.
                // 실측(LLM 산출물 430건)에서 추측이 맞아떨어지는 모양은 없었고, 글자로 남은
                // 별표가 사라지는 쪽만 있었다. 닫는 자리의 마커는 글자고, 추측은 블록
                // 끝에서 되돌린다.
                // 앞이 글자인 마커(`조합**이`)도 추측을 닫지 않고, 열지도 않는다 — 열면
                // 블록 끝까지 삼킨다. 글자다.
                // **막힌 여는 마커의 거울 짝.** `값**(합계)**를` 의 첫 `**` 는 앞이 글자, 뒤가 구두점이라
                // 열지 못하고 추측으로 열렸다. 같은 줄에서 같은 길이의 마커가 거울 모양(앞이 구두점)으로
                // 오면 그 짝이다 — 닫는 쪽이 "구두점 + 조사" 인 모양을 닫아 주는 규칙의 거울이라, 닫는
                // 마커 **뒤에도 글자(조사)가 와야** 한다. 뒤가 공백이면 글롭(`underfront.*`)이고, 그걸 짝으로
                // 받으면 마스킹 번호 `4***-…-003*` 의 홑 `*` 가 같은 줄 멀리의 글롭과 묶인다(실측). 글롭·주석
                // (`/* */`)은 여는 쪽 뒤가 공백이라, 마스킹 번호는 길이가 달라 여기 걸리지 않는다. **양 끝이 다 ASCII 영숫자면 수식이다**(`x**(y)**z`,
                // `2**(n-1)**2`) — 한국어 강조는 여는 쪽 앞이나 닫는 쪽 뒤에 한글이 온다. 백틱으로
                // 감싸 달라고 모델에게 부탁하지 않아도 되게 여기서 가른다.
                // 앞이 여는 괄호·따옴표면 거울이 아니라 다음 강조의 여는 마커다 — `2**(n-1) (**주의**)`
                // 의 둘째 `**` 를 닫기로 삼키면 `(` 까지 굵어지고 셋째가 글자로 남는다.
                Some(at)
                    if self.open[at].hemmed == Some(self.line)
                        && self.open[at].run == take
                        && prev.is_some_and(|p| !is_word_char(p) && !p.is_whitespace() && !is_opening_bracket(p))
                        && next.is_some_and(is_word_char)
                        && !(self.open[at].before.is_some_and(|c| c.is_ascii_alphanumeric())
                            && next.is_some_and(|c| c.is_ascii_alphanumeric())) =>
                {
                    self.open[at].guess = false;
                    self.repairs.guessed_pair += 1;
                    self.after_close = next;
                    self.close_at(at, out, v)
                }
                // 막힌 여는 마커가 또 왔다 — 앞의 것은 짝이 없었다(`x**(y)**z 와 값**(합계)**를` 의 `x**`).
                // 글자로 되돌리고 이쪽을 새 막힌 마커로 연다. 두면 앞의 것이 뒤의 거울 짝을 가로챈다.
                Some(at) if self.open[at].hemmed.is_some() && hemmed_here => {
                    self.reopen_at(at, out, v, (emph, take, c, after_space, prev, split));
                    let top = self.open.last_mut().expect("an entry was just pushed");
                    top.guess = true;
                    top.hemmed = Some(self.line);
                }
                Some(at)
                    if self.open[at].guess
                        && (!left || !after_space)
                        && !(left && self.open[at].hemmed.is_some() && prev.is_some_and(is_opening_bracket)) =>
                {
                    self.text_run(c, take, prev, next, out, v);
                }
                // 여는 자리의 마커가 왔는데 추측이 열려 있다 — 추측이 틀렸다. 되돌리고
                // 이쪽을 연다. `/* a */ 다음 *z*` 의 `*z` 가 여기다. 막힌 추측 뒤의 `(**주의`
                // 도 여기다 — 막힌 마커는 글자로 돌아가고 `**주의**` 가 온전히 열린다.
                Some(at) if self.open[at].guess => self.reopen_at(at, out, v, (emph, take, c, after_space, prev, split)),
                // 같은 종류가 열려 있고 앞이 공백이 아니면 여기가 닫는 자리다. 규칙 1.
                Some(at) if !after_space => {
                    self.after_close = next;
                    self.close_at(at, out, v)
                }
                // 앞이 공백인데 뒤로는 열 수 있다 — 여는 마커가 또 왔다. **먼저 열린 쪽이
                // 진다.** `채널**이다. …⏎**신분 공개**이` 에서 첫 `**` 는 짝 잃은 마커고
                // 둘째 줄이 온전한 굵게다 — CommonMark 도 슬랙도 그렇게 읽는다(실측). 먼저
                // 열린 마커는 앞이 공백이었으면 글자로 되돌리고, 글자였으면 버린다. 여기서
                // "닫기"로 읽으면 강조 범위가 뒤집힌다 — 그 고장이 원본이다. 규칙 2.
                Some(at) if left && at + 1 == self.open.len() => {
                    self.reopen_at(at, out, v, (emph, take, c, after_space, prev, split))
                }
                // 안쪽에 다른 종류가 열려 있으면 갈아 끼우지 못한다. 버린다.
                Some(_) if left => {}
                Some(at) => {
                    self.after_close = next;
                    self.close_at(at, out, v)
                }
                None if left => self.open.push(Open {
                    emph,
                    at: out.len(),
                    run: take,
                    ch: c,
                    guess: false,
                    after_space,
                    before: prev,
                    split,
                    hemmed: None,
                    line: self.line,
                }),
                // 열 수도 닫을 수도 없다. 일단 열어 두고 안 닫히면 글자로 되돌린다. 규칙 3.
                None => self.open.push(Open {
                    emph,
                    at: out.len(),
                    run: take,
                    ch: c,
                    guess: true,
                    after_space,
                    before: prev,
                    split,
                    hemmed: hemmed_here.then_some(self.line),
                    line: self.line,
                }),
            }
            i += take;
        }
        links.clear();
        self.links = links;
        if let Some(&last) = line.last() {
            // 다음 호출의 첫 글자에게 앞 글자를 남긴다. 한 줄을 나눠 넣어도
            // flanking 판정이 이어지는 이유다.
            self.prev = Some(last);
        }
    }

    /// 블록이 끝났다. 열린 것을 전부 정리한다.
    pub fn finish_block(&mut self, out: &mut String, v: &Vocab) {
        while let Some(top) = self.open.last() {
            if top.emph == Emph::Code && !self.preview {
                self.revert_code_span(out, v);
                continue;
            }
            self.finalize(out, v, false);
        }
        self.prev = None;
    }

    /// 안 닫힌 코드 스팬을 글자로 되돌린다.
    ///
    /// **블록이 끝나도록 닫는 런이 안 왔으면 그 백틱은 코드가 아니었다.** 그대로
    /// `<code>` 로 닫아 버리면 뒤에 오던 강조가 통째로 코드 안에 갇힌다 — 실제 문서에서
    /// `앞 ``` 뒤에 **굵게**` 의 굵게가 사라지고 있었다.
    ///
    /// 백틱만 되돌리고 끝내면 안 된다. 삼킨 내용은 코드로 읽혀서 강조가 안 걸린
    /// 상태다 — **도로 꺼내 다시 읽어야** 그 안의 강조가 산다.
    fn revert_code_span(&mut self, out: &mut String, v: &Vocab) {
        let Some(open) = self.open.pop() else { return };
        self.repairs.reverted_code_span += 1;
        out.truncate(open.at);
        if v.is_mrkdwn() {
            // 글자로 되돌린 런이다 — `mrkdwn` 에서는 백틱끼리 뗀다(`insert_marker`).
            insert_marker(out, open.at, (open.ch, open.run), open.before, false, v, &mut Repairs::default());
        } else {
            for _ in 0..open.run {
                out.push(open.ch);
            }
        }
        // 버퍼를 통째로 빌려 와서 다시 읽고 돌려준다. 새로 만들지 않는다.
        let src = std::mem::take(&mut self.code_src);
        // 다시 읽는 내용은 백틱 바로 뒤에서 시작한다. 줄 번호는 코드 스팬이 열린 줄로 되감고
        // 다시 읽으며 센다 — 안 그러면 막힌 마커의 "같은 줄" 검사가 줄을 넘어 통과한다
        // (`` `값**(합계)⏎)**를 ``). 다 읽으면 블록 층이 세어 둔 값으로 돌려놓는다.
        let line = self.line;
        self.line = open.line;
        self.prev = Some(open.ch);
        self.render(&src, out, v);
        self.line = line;
        // 다시 읽는 동안 새 코드 스팬이 열렸으면 그쪽 버퍼를 지키고, 아니면 돌려준다.
        if self.code_src.is_empty() {
            self.code_src = src;
            self.code_src.clear();
        }
    }

    /// 맨 위의 열린 마커를 물리고 이 자리에서 새로 연다 — 먼저 열린 쪽이 졌다.
    ///
    /// 홑마커는 글자로 되돌린다(글롭·주석·각주). `**` 는 추측이었고 앞이 공백이었을 때만
    /// 되돌린다(`2 ** 3`) — 진짜 여는 마커였다가 진 `**` 는 짝 잃은 마커라 버린다. 되돌리면
    /// 텔레그램 화면에 `**` 가 글자로 남는다.
    ///
    /// `fresh` 는 새로 열 마커 — (종류, 런 길이, 글자, 앞이 공백이었는가, 앞 글자, 쪼갠 조각인가).
    fn reopen_at(
        &mut self,
        at: usize,
        out: &mut String,
        v: &Vocab,
        fresh: (Emph, usize, char, bool, Option<char>, bool),
    ) {
        let (emph, take, c, after_space, before, split) = fresh;
        // `at` 위에 열린 것들은 먼저 정리한다 — `a*** **x` 처럼 추측 둘이 겹쳐 있을 때
        // 아래쪽이 물러난다. 위쪽을 두고 아래만 빼면 열린 것들의 순서가 깨진다.
        while self.open.len() > at + 1 {
            self.finalize(out, v, false);
        }
        let old = self.open.pop().expect("at is a valid index");
        if old.run == 1 || (old.guess && (old.after_space || old.split || old.hemmed.is_some())) {
            let inside = self.inside(old.ch, v);
            insert_marker(out, old.at, (old.ch, old.run), old.before, inside, v, &mut self.repairs);
        } else {
            self.repairs.dropped_marker += 1;
        }
        self.open.push(Open { emph, at: out.len(), run: take, ch: c, guess: false, after_space, before, split, hemmed: None, line: self.line });
    }

    fn prev_char(&self, line: &[char], i: usize) -> Option<char> {
        if i > 0 {
            Some(line[i - 1])
        } else {
            self.prev
        }
    }

    /// `at` 번째 열린 마커를 닫는다. 그 위에 열린 것들은 먼저 정리한다.
    ///
    /// `at` 은 짝이 맞아 닫히고, 그 위에 있던 것들은 짝 없이 정리된다.
    fn close_at(&mut self, at: usize, out: &mut String, v: &Vocab) {
        while self.open.len() > at + 1 {
            self.finalize(out, v, false);
        }
        self.finalize(out, v, true);
    }

    /// 맨 위 마커 하나를 확정한다 — 닫거나, 글자로 되돌리거나.
    ///
    /// `matched` 는 닫는 마커가 와서 닫는 것인가다. 아니면(블록이 끝났거나 바깥 것이 닫혀서)
    /// 저자 대신 닫아 주는 것이라 **고친 것**으로 센다.
    fn finalize(&mut self, out: &mut String, v: &Vocab, matched: bool) {
        let Some(open) = self.open.pop() else { return };

        // 원문의 태그는 마커가 아니다 — 되돌릴 글자도, 저자 대신 고친 강조도 없다. 비었으면
        // 버리고, 아니면 여닫는다.
        if let Emph::Tag(_) = open.emph {
            if out.len() > open.at {
                out.insert_str(open.at, v.open(open.emph));
                out.push_str(v.close(open.emph));
            }
            return;
        }

        // 내용이 비었으면 태그를 만들지 않는다. `<b></b>` 는 아무에게도 쓸모가 없다.
        let empty = out.len() == open.at;
        if open.guess || empty {
            // 추측이 빗나갔다. 홑마커는 글자로 되돌린다 — 각주(`참고*`), 글롭
            // (`underfront.*`), 곱셈(`2 * 3`)으로 쓰이는 글자라 버리면 내용 손실이다.
            // `**` 는 앞이 공백이었을 때만 되돌린다(`2 ** 3`). 앞이 글자인 `**` 가 홀로
            // 남을 이유는 없다 — 짝 잃은 닫는 마커고, 되돌리면 출력에 마커가 남는다.
            // 막힌 여는 마커도 되돌린다 — 짝 없는 `2**(n-1)` 의 `**` 는 거듭제곱이지 짝 잃은 마커가 아니다.
            if open.after_space || open.run == 1 || open.split || open.hemmed.is_some() {
                let inside = self.inside(open.ch, v);
                insert_marker(out, open.at, (open.ch, open.run), open.before, inside, v, &mut self.repairs);
            } else {
                self.repairs.dropped_marker += 1;
            }
            return;
        }
        if !matched {
            self.repairs.closed_emphasis += 1;
        }

        // **코드 스팬은 앞뒤 공백 하나를 벗긴다.** `` ` `` 처럼 내용이 백틱으로
        // 시작하거나 끝날 때 마커와 붙지 않게 끼워 넣는 공백이라, 내용이 아니다
        // (CommonMark). 안 벗기면 `<code> ` </code>` 처럼 없던 공백이 남는다.
        // 마커를 지우는 채널에서는 벗기지 않는다. 마커가 없으면 그 공백이 곧 낱말
        // 경계라, 벗기면 앞뒤 글자가 붙어 버린다.
        if open.emph == Emph::Code && !v.is_plain() {
            let body = &out[open.at..];
            if body.len() >= 2
                && body.starts_with(' ')
                && body.ends_with(' ')
                // `trim` 은 탭도 턴다. `<code> \t </code>` 의 바깥 공백은 벗겨야
                // 하므로, "전부 공백인가"는 ASCII 공백만으로 본다.
                && !body.chars().all(|c| c == ' ')
            {
                out.truncate(out.len() - 1);
                out.remove(open.at);
            }
        }
        // **내용에 백틱이 있으면 울타리를 늘린다.** 마크다운을 그대로 내보내는
        // 채널에서 백틱 하나로 감싸면 ``` ``` ``` 가 되어 코드 블록으로 읽힌다.
        // 내용 안의 가장 긴 런보다 하나 긴 울타리를 쓰고, 내용이 백틱으로 시작하거나
        // 끝나면 공백을 하나 끼워 마커와 떼어 놓는다(CommonMark).
        // 노션은 줄을 넘는 코드 스팬도 줄마다 닫는다 — 울타리는 줄마다 잡는다.
        if open.emph == Emph::Code && v.line_emphasis() && out[open.at..].contains('\n') {
            let mut buf = std::mem::take(&mut self.wrap);
            wrap_per_line(out, open.at, ("`", "`"), true, &mut buf);
            self.wrap = buf;
            self.mrkdwn_bounds(out, open.at, open.before, after_of(matched, self.after_close), v);
            return;
        }
        if open.emph == Emph::Code && v.open(Emph::Code) == "`" {
            let body = &out[open.at..];
            let longest = longest_run(body, '`');
            if longest > 0 {
                let pad = body.starts_with('`') || body.ends_with('`');
                // **한 번에 끼워 넣는다.** 한 글자씩 앞에 넣으면 넣을 때마다 내용
                // 전체가 밀려서 런이 길수록 제곱으로 는다.
                let mut fence = String::with_capacity(longest + 2);
                for _ in 0..longest + 1 {
                    fence.push('`');
                }
                if pad {
                    out.push(' ');
                }
                out.push_str(&fence);
                if pad {
                    fence.push(' ');
                }
                out.insert_str(open.at, &fence);
                self.mrkdwn_bounds(out, open.at, open.before, after_of(matched, self.after_close), v);
                return;
            }
        }
        // **GitHub 이 이 짝을 강조로 읽지 않으면 태그로 낸다.** GFM 은 CommonMark 의 flanking
        // 규칙을 따라서, 닫는 `**` 앞이 구두점이고 뒤에 글자가 오면 닫지 못한다 —
        // `**설정(config)**을` 이 별표째 글자로 남고, 짝이 뒤의 `**` 와 엇갈려 범위가
        // 뒤집힌다(실측 2026-09-30). 한국어는 조사가 붙어서 이 모양이 흔하다. `<strong>` 은
        // flanking 을 안 따지고 GitHub 이 그대로 그린다.
        let after = if matched { self.after_close } else { None };
        // **`mrkdwn` 은 굵게 안의 굵게를 못 쓴다** — 마커가 같은 `*` 라 `*배포 *목록**` 이 바깥에서 닫힌다.
        // 이미 굵은 자리라 안쪽 마커는 버려도 모양이 같다. 헤딩을 굵은 줄로 낼 때 흔하다(`## 배포 **목록**`).
        // 링크 라벨 안의 굵게도 바깥이 굵으면 버린다(`enclosing`) — `*제목 <주소|*링크*>*` 가 된다.
        if v.is_mrkdwn() && open.emph == Emph::Bold && self.inside('*', v) {
            return;
        }
        if v.html_emphasis() && open.emph != Emph::Code && !gfm_pairs(open.before, &out[open.at..], after) {
            self.repairs.tag_emphasis += 1;
            out.insert_str(open.at, v.open_html(open.emph));
            out.push_str(v.close_html(open.emph));
            return;
        }
        // **슬랙은 태그가 없어서 마커 안쪽에 U+2060(워드 조이너)을 끼운다.** 슬랙 `markdown_text` 도
        // 같은 자리에서 별표째 글자로 남겼다(실측 2026-10-01). 닫는 마커 바로 앞 글자가 공백도
        // 구두점도 아니면 닫히고, 워드 조이너가 그런 글자다 — 보이지 않고, U+200B 와 달리 그
        // 자리에서 줄을 가르지 않는다. 못 읽는 쪽에만 넣는다.
        if v.joiner_emphasis() && open.emph != Emph::Code {
            let (left, right) = gfm_sides(open.before, &out[open.at..], after);
            if !(left && right) {
                self.repairs.tag_emphasis += 1;
                // **안쪽 강조의 마커가 맞붙어 있으면 그쪽에도 끼운다.** `***중요(필수)***를` 은 기울임의
                // 닫는 `*` 뒤에 굵게의 조이너가 오게 되어, 이번에는 기울임이 앞 `)` 와 뒤 조이너
                // 사이에서 못 닫는다. 맞붙은 마커 런 너머가 구두점이면 런 바깥에도 하나 넣는다.
                let punct = |c: char| !c.is_alphanumeric() && !c.is_whitespace() && c != WORD_JOINER;
                let marker = |c: &char| matches!(c, '*' | '_' | '~');
                if !right {
                    let body = &out[open.at..];
                    let run = body.chars().rev().take_while(marker).count();
                    if run > 0 && body[..body.len() - run].chars().next_back().is_some_and(punct) {
                        out.insert(out.len() - run, WORD_JOINER);
                    }
                    out.push(WORD_JOINER);
                }
                if !left {
                    let body = &out[open.at..];
                    let run = body.chars().take_while(marker).count();
                    if run > 0 && body[run..].chars().next().is_some_and(punct) {
                        out.insert(open.at + run, WORD_JOINER);
                    }
                    out.insert(open.at, WORD_JOINER);
                }
            }
        }
        // 마크다운을 내는 채널에서 원문과 다른 마커로 썼으면 센다 — `_기울임_` → `*`, `__굵게__` → `**`.
        if !v.html_out() && !v.is_plain() && open.emph != Emph::Code {
            let written = v.open(open.emph);
            if written.chars().count() != open.run || !written.chars().all(|c| c == open.ch) {
                self.repairs.converted_marker += 1;
            }
        }
        if v.line_emphasis() && out[open.at..].contains('\n') {
            let mut buf = std::mem::take(&mut self.wrap);
            wrap_per_line(out, open.at, (v.open(open.emph), v.close(open.emph)), false, &mut buf);
            self.wrap = buf;
            self.mrkdwn_bounds(out, open.at, open.before, after, v);
            return;
        }
        out.insert_str(open.at, v.open(open.emph));
        out.push_str(v.close(open.emph));
        self.mrkdwn_bounds(out, open.at, open.before, after, v);
    }

    /// **`mrkdwn` 은 단어 경계에서만 마커를 읽는다** — 마커 바깥에 붙은 글자가 있으면 U+200B 로 뗀다.
    /// 조사가 붙는 한국어(`*마통*이`)는 이 모양이 기본이다. 레거시 `mrkdwn` 에서 이 자리를 강조로 못
    /// 잡는다는 관측과, U+200B 를 끼우던 옛 변환기가 있었다(`DESIGN.md` 3절). 슬랙에서 재지는 않았다.
    /// 앞은 원문에서 마커 바로 앞 글자, 뒤는 닫는 마커 다음 글자로 본다.
    fn mrkdwn_bounds(&mut self, out: &mut String, at: usize, before: Option<char>, after: Option<char>, v: &Vocab) {
        if !v.is_mrkdwn() {
            return;
        }
        let glued = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
        // 원문의 이웃이 태그 꺾쇠면 그 태그는 벗겨져서 너머의 글자가 붙을 수 있다(`**굵게**<span>뒤</span>`).
        // 그 글자까지 보지 않고 늘 뗀다 — 공백·구두점 옆이면 U+200B 가 없어도 같아서 잃는 것이 없다.
        // 앞이 마커 글자이고 바로 앞 강조가 같은 마커로 닫혔으면 둘이 붙어 런이 된다(`**a**__b__` 는 둘 다
        // `*`). `out` 은 스트리밍 중에 비어 있을 수 있어서 닫은 마커를 따로 기억해 둔다(`last_close`).
        let open_c = out[at..].chars().next();
        let marker_before = matches!(before, Some('*' | '_' | '~')) && self.last_close == open_c;
        let left = glued(before) || before == Some('>') || marker_before;
        let right = glued(after) || after == Some('<');
        self.last_close = out.chars().next_back();
        if left || right {
            self.repairs.tag_emphasis += 1;
        }
        if right {
            out.push(ZERO_WIDTH_SPACE);
        }
        if left {
            out.insert(at, ZERO_WIDTH_SPACE);
        }
    }

    /// `<…>` 를 읽는다 — 오토링크, 아는 HTML 태그, 주석. 셋 중 하나면 소비한 길이를
    /// 돌려주고, 아니면 `None` 이라 `<` 는 글자로 나간다.
    ///
    /// **LLM 산출물에서 실측된 셋이다.** `<https://…>` 는 mrkdwn 습관이 남은 링크
    /// (한 표본에서 124건)고, `<sub>`·`<br>` 은 마크다운에 없는 표현을 HTML 로 메운
    /// 것(74건)이다. 텔레그램은 모르는 태그를 받으면 400 이라 escape 해 왔는데, 그러면
    /// 화면에 `&lt;sub&gt;` 가 글자로 보인다. 태그는 벗기고 내용은 둔다 — 각색이 아니라
    /// 표처럼 **타깃에 그 구문이 없어서**다. `<br>` 만 줄바꿈으로 남긴다.
    ///
    /// 아는 태그만 벗긴다. `Vec<T>` 의 `<T>` 나 `1 < 2` 를 태그로 읽으면 글이 사라진다.
    fn angle(&mut self, line: &[char], i: usize, out: &mut String, v: &Vocab) -> Option<usize> {
        let rest = &line[i..];
        if starts_with(rest, "<!--") {
            let end = find_seq(&rest[4..], "-->")? + 4;
            self.repairs.stripped_html += 1;
            return Some(end + 3);
        }
        let close = rest.iter().position(|&c| c == '>')?;
        if starts_with(&rest[1..], "http://") || starts_with(&rest[1..], "https://") {
            let body = &rest[1..close];
            // `<url|텍스트>` 는 슬랙 레거시 링크다. 슬랙에서 긁어 온 글에 그대로 남는다 —
            // 한 표본의 124건이 전부 이 모양이었다. 주소와 텍스트를 가른다.
            let (url, label, bare) = match body.iter().position(|&c| c == '|') {
                Some(bar) => (&body[..bar], &body[bar + 1..], false),
                None => (body, body, true),
            };
            if url.iter().any(|c| c.is_whitespace()) {
                return None;
            }
            // 오토링크의 텍스트는 인라인으로 다시 읽지 않는다 — 주소 안의 `_` 가
            // 기울임이 되면 안 된다.
            // Slack hands `<url|text>` over with `&` already written as `&amp;`, so both halves are decoded.
            // A bare `<url>` is a CommonMark autolink, where references are not read.
            // 슬랙은 `<url|텍스트>` 를 `&` 가 이미 `&amp;` 인 채로 넘겨서 양쪽을 다 푼다. 텍스트 없는
            // `<url>` 은 CommonMark 오토링크라 참조를 읽지 않는다.
            let mut href = String::with_capacity(url.len());
            let decoded: Vec<char>;
            let label = if bare || !v.decodes_entities() {
                href.extend(url.iter());
                label
            } else {
                push_decoded(url, &mut href);
                let mut plain = String::with_capacity(label.len());
                push_decoded(label, &mut plain);
                decoded = plain.chars().collect();
                &decoded
            };
            let mut text = std::mem::take(&mut self.scratch);
            text.clear();
            // 텍스트 없는 `<url>` 의 라벨은 주소 그대로다 — 본문 이스케이프(GitHub 의 `\~`)을 하면
            // 주소와 달라져 오토링크 대신 `[…](…)` 로 풀린다. HTML 로 가는 채널만 escape 한다.
            if bare {
                for &c in label {
                    v.code_char(c, &mut text);
                }
            } else {
                self.text_chars(label, &mut text, v);
            }
            if !bare && !v.html_out() && !v.is_plain() {
                self.repairs.converted_marker += 1;
            }
            if self.in_anchor {
                v.unlinked(&text, &href, out);
            } else {
                v.link(&text, &href, out);
            }
            self.scratch = text;
            self.prev = Some('>');
            return Some(close + 1);
        }
        let closing = rest.get(1) == Some(&'/');
        let name_at = if closing { 2 } else { 1 };
        let mut j = name_at;
        while j < close && rest[j].is_ascii_alphanumeric() {
            j += 1;
        }
        let name = &rest[name_at..j];
        // 이름 뒤는 속성(공백)이거나 `/>` 거나 바로 `>` 다. 아니면 태그 모양이 아니다.
        if name.is_empty() || !(rest[j] == '>' || rest[j] == '/' || rest[j].is_whitespace()) {
            return None;
        }
        if !is_known_tag(name) {
            return None;
        }
        // **GitHub 은 인라인 태그를 그린다 — 벗기지 않고 그대로 둔다**(실측 2026-09-30). LLM 이
        // `<sub>`·`<kbd>` 로 적은 뜻이 거기서는 산다. 예외는 **태그뿐인 줄**이다 — 줄 첫머리의 여는
        // 태그 뒤가 줄 끝까지 공백이면 GFM 이 HTML 블록을 열어 빈 줄까지 마크다운을 안 읽는다
        // (`<br>` 한 줄 뒤의 `**굵게**` 가 글자로 보였다). 그런 줄만 벗긴다. 봇 꼬리말
        // `<sub>모델 · 토큰</sub>` 처럼 태그 뒤에 글이 오면 HTML 블록이 아니라 살린다(실사용 보고,
        // GitHub 렌더 API 로 `<p><sub>…</sub></p>` 확인). 줄이 태그뿐인지는 블록 층이 줄 끝이나 다음
        // 글자가 올 때까지 붙들어서 안다(`safe_cut`).
        //
        // 태그뿐인지는 **출력**으로 본다 — 뒤에 주석이나 이 채널이 벗기는 태그만 있으면 출력에는 이 태그
        // 하나만 남는다(`<br><!-- x -->`). 공백은 GFM 처럼 스페이스와 탭만 친다.
        //
        // `details`·`summary` 는 GitHub 이 그리지만 **블록** 태그라 벗긴다(내용은 남는다). 줄 첫머리
        // `<details>` 는 HTML 블록을 열어 그 안의 마크다운과 우리 이스케이프(`\~`)이 글자로 보이고, 안 닫히면
        // 코멘트 끝까지 접힌다 — 살리려면 블록 층이 HTML 블록을 통째로 통과시켜야 한다(SPEC 4절).
        //
        // **브라우저 채널은 자리와 상관없이 살린다** — 마크다운으로 다시 읽히지 않는다.
        //
        // 살릴 때는 **속성을 버리고 이름만 다시 쓰고, 강조와 같은 스택에 올린다.** 출력이
        // `innerHTML` 로 들어가는 채널에서 `<span onclick=…>` 을 그대로 내면 안 되고, 원문의
        // 태그는 짝이 안 맞거나(`<sub>` 만 열고 끝) 강조와 엇갈리기(`**a<sub>b**c</sub>`)
        // 일쑤다(퍼즈가 잡았다). 스택에 올리면 강조와 같은 규칙으로 닫히고 중첩이 바르다 —
        // 짝 없는 닫는 태그는 버리고, 안 닫힌 여는 태그는 블록 끝에서 닫는다.
        let tag = inline_tag(name);
        let br = eq_ignore_case(name, "br");
        if (v.is_html() || v.html_emphasis()) && (tag.is_some() || br) {
            // 표 칸 첫머리는 `| ` 뒤라 줄 첫머리가 아니다.
            let at_line_start = !self.in_cell && self.prev_char(line, i).is_none_or(|c| c == '\n');
            // 태그뿐인 줄인지는 줄 첫머리에서만 잰다 — `renders_empty` 는 줄 끝까지 훑어서, 태그마다
            // 재면 `<sub><sub>…` 한 줄이 제곱 시간이 된다(브라우저 채널 500KB 에 20초 넘게).
            let github_start = !v.is_html() && at_line_start && renders_empty(&rest[close + 1..], v);
            if closing && !v.is_html() && tag.is_some() && self.stripped_tags.last() == tag.as_ref() {
                // 여는 쪽을 벗겼다 — 닫는 쪽만 남기지 않는다. **이름이 맞을 때만**이다 —
                // `<sub>a <kbd>x</kbd></sub>` 의 `</kbd>` 를 벗기면 `</sub>` 만 홀로 남는다.
                self.stripped_tags.pop();
            } else if github_start {
                if let (false, Some(t)) = (closing, tag) {
                    self.stripped_tags.push(t);
                }
            } else {
                match tag {
                    None => {
                        if !closing {
                            out.push_str("<br>");
                        }
                    }
                    Some(t) if closing => {
                        if let Some(at) = self.open.iter().rposition(|o| o.emph == Emph::Tag(t)) {
                            self.after_close = None;
                            self.close_at(at, out, v);
                        }
                    }
                    Some(t) => self.open.push(Open {
                        emph: Emph::Tag(t),
                        at: out.len(),
                        run: 1,
                        ch: '<',
                        guess: false,
                        after_space: false,
                            before: self.prev_char(line, i),
                        split: false,
                        hemmed: None,
                        line: self.line,
                    }),
                }
                self.prev = Some('>');
                return Some(close + 1);
            }
        }
        // 여기까지 오면 태그를 벗긴다(GitHub 칸 안의 `<br>` 만 그대로 둔다).
        if !(self.in_cell && v.html_emphasis() && !closing && eq_ignore_case(name, "br")) {
            self.repairs.stripped_html += 1;
        }
        if !closing && eq_ignore_case(name, "br") {
            // **표 칸 안의 `<br>` 은 줄바꿈으로 못 바꾼다** — 칸 안에 `\n` 이 들어가면 GFM 은
            // 그 뒤를 새 행으로 읽어 내용이 엉뚱한 열로 간다. 칸 안 줄바꿈은 GFM 에서 흔히
            // `<br>` 로 쓰므로 그걸 그리는 GitHub 에는 그대로 두고, 나머지는 공백으로 편다.
            //
            // **노션은 칸 안이든 밖이든 `<br>` 을 그린다**(실측 2026-10-01) — 한 블록 안의 줄바꿈이라
            // `\n` 으로 바꾸면 인용은 둘로 갈리고 강조는 줄을 넘는다. 그대로 둔다.
            if v.keeps_br() {
                out.push_str("<br>");
                self.prev = Some(' ');
            } else if self.in_cell {
                if v.html_emphasis() {
                    out.push_str("<br>");
                } else {
                    out.push(' ');
                }
                self.prev = Some(' ');
            } else {
                out.push('\n');
                self.prev = Some('\n');
            }
        }
        Some(close + 1)
    }

    fn render_link(&mut self, text: &[char], url: &[char], out: &mut String, v: &Vocab) {
        self.render_target(text, url, out, v, false);
    }

    fn render_image(&mut self, alt: &[char], url: &[char], out: &mut String, v: &Vocab) {
        self.render_target(alt, url, out, v, true);
    }

    fn render_target(&mut self, text: &[char], url: &[char], out: &mut String, v: &Vocab, image: bool) {
        let mut scratch = std::mem::take(&mut self.scratch);
        scratch.clear();
        // Decoded before the scheme is checked, so `javascript&#58;` cannot slip past the allowlist.
        // 스킴을 보기 전에 푼다 — `javascript&#58;` 가 허용 목록을 빠져나가지 못하게.
        let mut href = String::with_capacity(url.len());
        if v.decodes_entities() {
            push_address(url, &mut href);
        } else {
            href.extend(url.iter());
        }
        let loads = image && v.loads_image(&href);
        // <img>의 alt는 HTML 본문이 아니라 글자다. 링크로 내리는 이미지의 라벨은 서식을 유지한다.
        let plain;
        let label_vocab = if loads {
            plain = Vocab::new(crate::Channel::Plain);
            &plain
        } else {
            v
        };
        // 링크 텍스트는 자기만의 인라인 상태로 렌더한다. 바깥 강조와 섞이지 않는다.
        if self.target_depth < MAX_TARGET_DEPTH {
            let mut nested = Inline::new();
            nested.target_depth = self.target_depth + 1;
            // 라벨이 들어갈 자리가 실제 `<a>`일 때만 안쪽 링크를 글자로 내린다. 바깥이 차단되거나
            // 한도를 넘어 글자로 나가면 안쪽 링크는 살아도 된다.
            nested.in_anchor = self.in_anchor || (!loads && v.makes_anchor(&href));
            // 표 칸 안의 라벨도 줄을 바꿀 수 없다.
            nested.in_cell = self.in_cell;
            // 바깥에서 열린 `mrkdwn` 마커를 넘긴다 — 라벨 안의 같은 마커가 바깥 강조와 엉키지 않게.
            if v.is_mrkdwn() {
                nested.enclosing = ['*', '_', '~'].iter().filter(|&&m| self.inside(m, v)).fold(0, |b, &m| b | marker_bit(m));
            }
            nested.render(text, &mut scratch, label_vocab);
            nested.finish_block(&mut scratch, label_vocab);
            self.repairs.add(nested.repairs);
        } else {
            // 한도를 넘은 라벨은 원문 글자로 낸다 — 내용은 보존하고 재귀만 멈춘다.
            self.text_chars(text, &mut scratch, label_vocab);
        }
        // <a> 안에 <a>를 둘 수 없다. 안쪽 링크와 이미지의 링크 폴백은 주소를 글자로 보존한다.
        if self.in_anchor && !loads {
            v.unlinked(&scratch, &href, out);
        } else if image {
            v.image(&scratch, &href, out);
        } else {
            v.link(&scratch, &href, out);
        }

        self.scratch = scratch;
    }
}

/// GFM(CommonMark)이 `before` + 마커 + `body` + 마커 + `after` 를 강조로 읽는가.
///
/// 여는 마커는 좌측 flanking, 닫는 마커는 우측 flanking 이어야 한다. 구두점은 CommonMark
/// 0.31 처럼 기호까지 친다 — 글자·숫자·공백이 아니면 구두점이다(`🔥` 도).
///
/// **이웃이 태그 경계면 읽는다고 보지 않는다.** `before`·`after` 는 원문 글자인데, 마커에
/// 붙은 태그나 주석이 벗겨지면(`**x.**<font>y`) 출력의 이웃은 그 너머 글자가 된다. 태그
/// 너머를 보려면 조각을 더 붙들어야 해서, 그 자리는 판정 없이 태그로 낸다.
fn gfm_pairs(before: Option<char>, body: &str, after: Option<char>) -> bool {
    let (left, right) = gfm_sides(before, body, after);
    left && right
}

/// [`gfm_pairs`] 를 양쪽으로 나눠 본다 — (여는 마커가 열리는가, 닫는 마커가 닫히는가).
fn gfm_sides(before: Option<char>, body: &str, after: Option<char>) -> (bool, bool) {
    let punct = |c: char| !c.is_alphanumeric() && !c.is_whitespace();
    let (Some(first), Some(last)) = (body.chars().next(), body.chars().next_back()) else {
        return (true, true);
    };
    let left = before != Some('>')
        && !first.is_whitespace()
        && (!punct(first) || before.is_none_or(|b| b.is_whitespace() || punct(b)));
    let right = after != Some('<')
        && !last.is_whitespace()
        && (!punct(last) || after.is_none_or(|a| a.is_whitespace() || punct(a)));
    (left, right)
}

/// 슬랙에서 마커가 못 읽히는 자리에 끼우는 글자. 보이지 않고 줄도 가르지 않는다.
const WORD_JOINER: char = '\u{2060}';

/// `mrkdwn` 마커 글자의 비트(`Inline::enclosing`).
fn marker_bit(c: char) -> u8 {
    match c {
        '*' => 1,
        '_' => 2,
        '~' => 4,
        _ => 0,
    }
}

/// `mrkdwn` 에서 글자로 쓴 `c` 를 닮은 글자로 바꿀 자리면 그 글자다 — `∗`(U+2217) `＿`(U+FF3F) `∼`(U+223C).
///
/// 레거시 `mrkdwn` 은 단어 경계에서만 마커를 읽는다. **여는 자리**는 앞이 글자·숫자가 아니고 뒤가 공백이
/// 아닌 곳이다 — `SELECT * FROM` 의 `*` 는 뒤가 공백이라 열지 못해 그대로 둔다. `5~6월` 처럼 앞이 글자면
/// 둔다. **닫는 자리**는 앞이 공백이 아니고 뒤가 글자·숫자가 아닌 곳인데, 같은 마커로 그리는 강조 안
/// (`inside`)에서만 닫을 짝이 있다 — `*굵게 5∗ 끝*`. 바깥의 닫는 쪽 글자(`경로~`)는 여는 마커가 하나도
/// 안 남아서 짝을 못 맺는다. 런은 글자마다 본다 — `MY__VAR` 의 둘째 `_` 는 앞이 `_` 라 여는 자리다.
/// 슬랙에서 재지는 않았다.
pub(crate) fn mrkdwn_alike(c: char, prev: Option<char>, next: Option<char>, inside: bool) -> Option<char> {
    let alike = match c {
        '*' => '\u{2217}',
        '_' => '\u{FF3F}',
        '~' => '\u{223C}',
        _ => return None,
    };
    let opens = !prev.is_some_and(char::is_alphanumeric) && next.is_some_and(|n| !n.is_whitespace());
    let closes = inside && prev.is_some_and(|p| !p.is_whitespace()) && !next.is_some_and(char::is_alphanumeric);
    (opens || closes).then_some(alike)
}

/// `mrkdwn` 에서 마커와 붙은 글자를 떼는 글자(`Inline::mrkdwn_bounds`).
const ZERO_WIDTH_SPACE: char = '\u{200B}';

/// 닫는 마커 다음 글자. 저자 대신 닫은 것이면 없다.
fn after_of(matched: bool, after_close: Option<char>) -> Option<char> {
    if matched { after_close } else { None }
}

/// 강조 범위를 **줄마다** 감싼다 — `at` 부터 끝까지가 범위다. 줄 끝에서 닫고, 다음 줄은 블록 층이
/// 쓴 접두사(`> `·들여쓰기) 뒤에서 다시 연다. 줄 끝 공백은 닫는 마커 밖으로 뺀다 — 공백 뒤의
/// 닫는 마커는 닫기가 아니다. 내용이 없는 줄은 감싸지 않는다(`****` 가 된다).
///
/// 노션이 줄을 넘는 `**…**` 의 짝을 못 맞춰서다(실측 2026-10-01): `**줄을\n넘는 굵게**` 는 굵게가
/// 사라지고 `**` 가 비쳤고, 인용·목록 안에서는 굵게가 통째로 사라졌다. 줄마다 감싸면 다 그렸다.
///
/// `code` 면 코드 스팬이다 — 울타리를 줄마다 그 줄의 가장 긴 백틱 런보다 하나 길게 잡고, 줄이
/// 백틱으로 시작하거나 끝나면 공백을 끼운다(CommonMark). 범위는 `buf` 에 옮겨 두고 다시 쓴다 —
/// 재사용 버퍼라 데워진 뒤에는 할당이 없다.
fn wrap_per_line(out: &mut String, at: usize, marker: (&str, &str), code: bool, buf: &mut String) {
    buf.clear();
    buf.push_str(&out[at..]);
    out.truncate(at);
    for (i, line) in buf.split('\n').enumerate() {
        if i > 0 {
            out.push('\n');
        }
        let lead = if i == 0 { 0 } else { line.len() - line.trim_start_matches([' ', '\t', '>']).len() };
        let (prefix, rest) = line.split_at(lead);
        let text = rest.trim_end_matches([' ', '\t']);
        out.push_str(prefix);
        if text.is_empty() {
            out.push_str(rest);
            continue;
        }
        if code {
            let fence = longest_run(text, '`') + 1;
            let pad = text.starts_with('`') || text.ends_with('`');
            out.extend(std::iter::repeat_n('`', fence));
            if pad {
                out.push(' ');
            }
            out.push_str(text);
            if pad {
                out.push(' ');
            }
            out.extend(std::iter::repeat_n('`', fence));
        } else {
            out.push_str(marker.0);
            out.push_str(text);
            out.push_str(marker.1);
        }
        out.push_str(&rest[text.len()..]);
    }
}

/// 짝을 못 찾은 마커를 글자로 되돌려 `at` 에 끼운다. 본문 글자라 채널의 이스케이프를 따른다 —
/// GitHub 에서 맨몸 `~` 로 되돌리면 뒤의 `~` 와 짝지어 취소선이 된다.
/// `before` 는 원문에서 마커 바로 앞 글자, `inside` 는 같은 마커로 그리는 강조 안인가다(`mrkdwn` 의 닮은
/// 글자 판단, [`mrkdwn_alike`]). 뒤 글자는 `out` 의 `at` 뒤에서 본다 — 되돌리는 마커의 내용이 거기 있다.
fn insert_marker(
    out: &mut String,
    at: usize,
    (c, run): (char, usize),
    before: Option<char>,
    inside: bool,
    v: &Vocab,
    repairs: &mut Repairs,
) {
    // `mrkdwn` 의 글자 마커는 본문 글자와 같은 규칙이다 — 글자마다 앞뒤를 보고 읽힐 자리면 닮은 글자로.
    if v.is_mrkdwn() && c != '`' {
        let after = out[at..].chars().next();
        let mut s = String::with_capacity(run * 3);
        for k in 0..run {
            let p = if k == 0 { before } else { Some(c) };
            let n = if k + 1 < run { Some(c) } else { after };
            match mrkdwn_alike(c, p, n, inside) {
                Some(a) => {
                    repairs.escaped_char += 1;
                    s.push(a);
                }
                None => s.push(c),
            }
        }
        out.insert_str(at, &s);
        return;
    }
    let escaped = v.escapes(c);
    if escaped {
        repairs.escaped_char += run;
    }
    // `mrkdwn` 은 글자 백틱끼리 U+200B 로 뗀다(`Vocab::escape_char`) — 되돌린 런도, 그 앞뒤 백틱과도.
    if c == '`' && v.is_mrkdwn() {
        let mut s = String::with_capacity(run * 4 + 3);
        let mut prev = before.or_else(|| out[..at].chars().next_back());
        for _ in 0..run {
            if prev == Some('`') {
                s.push(ZERO_WIDTH_SPACE);
            }
            s.push('`');
            prev = Some('`');
        }
        if out[at..].starts_with('`') {
            s.push(ZERO_WIDTH_SPACE);
        }
        out.insert_str(at, &s);
        return;
    }
    for _ in 0..run {
        out.insert(at, c);
        if escaped {
            out.insert(at, '\\');
        }
    }
}

const MAX_TARGET_DEPTH: u8 = 32;

/// How deep parentheses may nest in an address. Past this they count as unbalanced. Streaming reads an unbalanced
/// word again for every link in it, and each of those links is one level deeper, so without a limit a long word
/// of cut links takes O(n²).
///
/// 주소 안의 괄호가 겹칠 수 있는 깊이. 이보다 깊으면 짝이 안 맞는 것으로 친다. 스트리밍은 짝이 안 맞는 낱말을
/// 그 안의 링크마다 다시 읽는데, 뒤의 링크일수록 한 겹씩 깊어진다. 한도가 없으면 잘린 링크가 이어진 긴
/// 낱말에서 O(n²)이 된다.
pub(crate) const MAX_ADDRESS_DEPTH: usize = 32;

/// Finds the bracket pairs and the end of the address after each one in a single backward pass, and fills `links`.
/// Scanning to the end of the line again for every unpaired `[` takes O(n²) on `[[[[…`. The first value in the
/// slot of each `]` links to the next `]`, so no separate stack is needed.
///
/// The address ends at the `)` that balances its parentheses before the next space, as in CommonMark
/// (`/A_(B)`). If there is none, it ends at the first `)`, so a link with a missing `)` stays a link. `\(` and
/// `\)` are not counted when balancing, but that first `)` may be an escaped one. `block.rs` `AddressScan` follows
/// the same rule while streaming.
///
/// 대괄호 짝과 그 뒤 주소의 끝을 역순 한 번으로 찾아 `links` 에 채운다. 짝 없는 `[` 마다 줄 끝까지 다시 훑으면
/// `[[[[…` 에서 O(n²)이 된다. `]` 자리의 첫 값으로 다음 `]` 를 이어 별도 스택도 피한다.
///
/// 주소는 다음 공백 전에 괄호 짝이 맞는 `)` 에서 끝난다 — CommonMark 와 같다(`/A_(B)`). 그런 `)` 가 없으면 첫
/// `)` 에서 끝나서, `)` 가 빠진 링크도 링크로 남는다. 짝을 셀 때 `\(` 와 `\)` 는 빼지만, 그 첫 `)` 는 막은 것일 수도
/// 있다. 스트리밍 중에는 `block.rs` 의 `AddressScan` 이 같은 규칙을 따른다.
fn index_links(line: &[char], links: &mut Vec<(usize, usize)>) {
    let missing = line.len();
    links.clear();
    links.resize(line.len(), (missing, missing));
    let mut close = missing;
    // `first` is the first `)` to the right. `open` is the nearest unmatched `)` of this word, and the slot of
    // each `)` holds the one after it and how deep the pairs inside it nest, so no separate stack is needed.
    // The slot of `(` holds the address end.
    // `first` 는 오른쪽의 첫 `)` 다. `open` 은 이 낱말에서 가장 가까운 짝 없는 `)` 고, `)` 자리마다 그다음 것과
    // 그 안의 짝이 몇 겹인지 적어 두어 별도 스택이 없다. `(` 자리에는 주소의 끝을 적는다.
    let mut first = missing;
    let mut open = missing;
    for i in (0..line.len()).rev() {
        match line[i] {
            ' ' | '\t' | '\n' => open = missing,
            ')' => {
                first = i;
                if !escaped(line, i) {
                    links[i] = (open, 0);
                    open = i;
                }
            }
            '(' => {
                let balanced = open < missing && links[open].1 <= MAX_ADDRESS_DEPTH;
                links[i].1 = if balanced { open } else { first };
                if open < missing && !escaped(line, i) {
                    let depth = links[open].1 + 1;
                    open = links[open].0;
                    if open < missing {
                        links[open].1 = links[open].1.max(depth);
                    }
                }
            }
            ']' => {
                links[i].0 = close;
                close = i;
            }
            '[' if close < missing => {
                let end = close;
                close = links[end].0;
                if line.get(end + 1) == Some(&'(') && links[end + 1].1 < missing {
                    links[i] = (end, links[end + 1].1);
                }
            }
            _ => {}
        }
    }
}

/// `[텍스트](url)`을 색인에서 찾는다. 한 줄 안에서만 본다(`SPEC.md` 8절).
fn find_link(line: &[char], at: usize, links: &[(usize, usize)]) -> Option<((usize, usize), usize, usize)> {
    let (j, k) = links[at];
    (j < line.len()).then_some(((at + 1, j), j + 2, k))
}

/// `[[` 로 시작하는 `s` 에서 위키링크의 길이(`]]` 까지). 같은 줄 안에서 닫혀야 하고, 비어 있으면
/// 위키링크가 아니다. 아니면 훑다 멈춘 자리를 `Err` 로 돌려준다 — 그 앞에서 시작하는 `[[` 도 같은 꼬리를
/// 보니 닫히지 않는다. 그 자리를 잊고 `[[` 마다 다시 훑으면 `[[[[…`에서 O(n²)이 된다.
fn wikilink_len(s: &[char]) -> Result<usize, usize> {
    let mut j = 2;
    while j + 1 < s.len() {
        match s[j] {
            '\n' => return Err(j),
            ']' if s[j + 1] == ']' => return if j > 2 { Ok(j + 2) } else { Err(j) },
            _ => j += 1,
        }
    }
    Err(s.len())
}

/// The named references that are decoded. The full HTML list has 2,125 names (about 20 KB in every build);
/// these are the ones a model writes to avoid `<` `>` `&` or quotes. Any other name stays as written.
///
/// 푸는 이름. HTML 전체 목록은 2,125개(빌드마다 약 20KB)라, 모델이 `<` `>` `&` 와 따옴표를 피하려고 쓰는
/// 것만 둔다. 나머지 이름은 쓴 그대로 남는다.
const ENTITIES: [(&str, char); 6] =
    [("&lt;", '<'), ("&gt;", '>'), ("&amp;", '&'), ("&quot;", '"'), ("&apos;", '\''), ("&nbsp;", '\u{A0}')];

/// Longest reference [`entity`] reads: `&#1114111;`, `&#x10FFFF;`.
/// [`entity`] 가 읽는 가장 긴 참조 — `&#1114111;`, `&#x10FFFF;`.
const ENTITY_MAX: usize = 10;

/// The entity reference `s` starts with, as (character, length). Numeric references follow CommonMark: up to 7
/// decimal or 6 hex digits. Control characters are left as written, because a decoded line break would split
/// a block that is already laid out.
///
/// `s` 첫머리의 엔티티 참조 — (글자, 길이). 숫자 참조는 CommonMark 를 따라 십진수 7자리, 십육진수 6자리까지다.
/// 제어 문자는 쓴 그대로 둔다 — 줄바꿈을 풀면 이미 배치한 블록이 갈린다.
fn entity(s: &[char]) -> Option<(char, usize)> {
    if s.get(1) != Some(&'#') {
        return ENTITIES.iter().find(|(name, _)| starts_with(s, name)).map(|&(name, c)| (c, name.len()));
    }
    let (from, radix, max) = if matches!(s.get(2), Some('x' | 'X')) { (3, 16, 6) } else { (2, 10, 7) };
    let mut n = 0;
    let mut i = from;
    while let Some(d) = s.get(i).and_then(|c| c.to_digit(radix)) {
        if i == from + max {
            return None;
        }
        n = n * radix + d;
        i += 1;
    }
    if i == from || s.get(i) != Some(&';') {
        return None;
    }
    char::from_u32(n).filter(|c| !c.is_control()).map(|c| (c, i + 1))
}

/// Where a reference that may still be arriving starts, if `s` ends inside one. Streaming holds from there
/// (`safe_cut`): at most 9 characters, and `a & b` or `AT&T` is released on the next character.
///
/// `s` 가 아직 오고 있는 참조 안에서 끝나면 그 참조의 시작 자리다. 스트리밍이 거기서부터 붙든다(`safe_cut`)
/// — 많아야 아홉 글자고, `a & b` · `AT&T` 는 다음 글자에서 풀린다.
pub(crate) fn entity_tail(s: &[char]) -> Option<usize> {
    let from = s.len().saturating_sub(ENTITY_MAX - 1);
    let at = from + s[from..].iter().rposition(|&c| c == '&')?;
    let t = &s[at..];
    let open = if t.get(1) == Some(&'#') {
        let hex = matches!(t.get(2), Some('x' | 'X'));
        let (digits, radix, max) = if hex { (&t[3..], 16, 6) } else { (&t[2..], 10, 7) };
        digits.len() <= max && digits.iter().all(|c| c.is_digit(radix))
    } else {
        ENTITIES.iter().any(|(name, _)| t.len() < name.len() && t.iter().zip(name.chars()).all(|(a, b)| *a == b))
    };
    open.then_some(at)
}

/// Where the reference `s` ends with starts, if it ends right after one.
/// `s` 가 참조 하나로 끝나면 그 시작 자리.
pub(crate) fn closed_entity_tail(s: &[char]) -> Option<usize> {
    if s.last() != Some(&';') {
        return None;
    }
    let from = s.len().saturating_sub(ENTITY_MAX);
    let at = from + s[from..].iter().rposition(|&c| c == '&')?;
    entity(&s[at..]).filter(|&(_, len)| at + len == s.len()).map(|_| at)
}

/// Appends `s` with its entity references decoded once.
/// `s` 의 엔티티 참조를 한 번 풀어 붙인다.
fn push_decoded(s: &[char], out: &mut String) {
    let mut i = 0;
    while i < s.len() {
        let (c, len) = if s[i] == '&' { entity(&s[i..]).unwrap_or(('&', 1)) } else { (s[i], 1) };
        out.push(c);
        i += len;
    }
}

/// Appends a link address for a channel that does not read Markdown again: references are decoded, and `\(` and
/// `\)` lose the backslash. A `\\` pair is copied as it is, so its second half does not escape what follows.
///
/// 마크다운을 다시 읽지 않는 채널에 링크 주소를 붙인다. 참조를 풀고, `\(` 와 `\)` 의 역슬래시를 뗀다. `\\` 는
/// 둘 다 그대로 옮긴다 — 뒤쪽 것이 다음 글자를 막는 것으로 읽히지 않게.
fn push_address(url: &[char], out: &mut String) {
    let mut from = 0;
    let mut i = 0;
    while i + 1 < url.len() {
        if url[i] != '\\' {
            i += 1;
            continue;
        }
        if matches!(url[i + 1], '(' | ')') {
            push_decoded(&url[from..i], out);
            from = i + 1;
        }
        i += 2;
    }
    push_decoded(&url[from..], out);
}

fn starts_with(chars: &[char], s: &str) -> bool {
    let mut it = chars.iter();
    s.chars().all(|c| it.next() == Some(&c))
}

fn find_seq(chars: &[char], s: &str) -> Option<usize> {
    (0..chars.len()).find(|&k| starts_with(&chars[k..], s))
}

fn eq_ignore_case(chars: &[char], s: &str) -> bool {
    chars.len() == s.len() && chars.iter().zip(s.chars()).all(|(a, b)| a.eq_ignore_ascii_case(&b))
}

/// 벗겨도 되는 HTML 태그. 마크다운이 못 적는 표현을 LLM 이 HTML 로 메울 때 쓰는 것들이다.
/// 링크(`<a>`)는 없다 — 벗기면 주소가 사라진다.
const KNOWN_TAGS: [&str; 23] = [
    "br", "sub", "sup", "b", "strong", "i", "em", "u", "s", "strike", "del", "code", "span",
    "div", "p", "small", "mark", "kbd", "font", "center", "details", "ins", "summary",
];

pub(crate) fn is_known_tag(name: &[char]) -> bool {
    KNOWN_TAGS.iter().any(|t| eq_ignore_case(name, t))
}

/// 덜 온 이름 `name` 이 아는 태그의 앞부분일 수 있는가. 빈 이름은 무엇이든 될 수 있다.
/// 스트리밍이 `<` 를 붙들지 놓을지 정할 때 본다(`safe_cut`).
pub(crate) fn known_tag_prefix(name: &[char]) -> bool {
    KNOWN_TAGS.iter().any(|t| {
        name.len() <= t.len() && name.iter().zip(t.chars()).all(|(a, b)| a.eq_ignore_ascii_case(&b))
    })
}

/// 이 채널의 출력에서 아무것도 안 남기는가 — 스페이스·탭, 주석, 이 채널이 벗기는 태그뿐인가. 줄
/// 첫머리 태그 뒤가 이렇다면 출력은 태그뿐인 줄이라 GFM 이 HTML 블록을 연다.
fn renders_empty(rest: &[char], v: &Vocab) -> bool {
    let mut i = 0;
    while i < rest.len() {
        match rest[i] {
            ' ' | '\t' => i += 1,
            '<' if starts_with(&rest[i..], "<!--") => match find_seq(&rest[i + 4..], "-->") {
                Some(end) => i += 4 + end + 3,
                None => return false,
            },
            '<' => {
                let closing = rest.get(i + 1) == Some(&'/');
                let at = i + 1 + usize::from(closing);
                let mut j = at;
                while j < rest.len() && rest[j].is_ascii_alphanumeric() {
                    j += 1;
                }
                let name = &rest[at..j];
                let kept = inline_tag(name).is_some() || eq_ignore_case(name, "br");
                if name.is_empty() || !is_known_tag(name) || (kept && v.html_emphasis()) {
                    return false;
                }
                match rest[j..].iter().position(|&c| c == '>') {
                    Some(end) => i = j + end + 1,
                    None => return false,
                }
            }
            _ => return false,
        }
    }
    true
}

/// 살려 둘 인라인 태그의 번호([`INLINE_TAGS`]). `<br>` 은 짝이 없어 여기 없다.
fn inline_tag(name: &[char]) -> Option<u8> {
    INLINE_TAGS.iter().position(|(t, _, _)| eq_ignore_case(name, t)).map(|p| p as u8)
}

/// 같은 글자가 이어진 가장 긴 길이.
fn longest_run(s: &str, c: char) -> usize {
    let mut best = 0;
    let mut cur = 0;
    for x in s.chars() {
        if x == c {
            cur += 1;
            best = best.max(cur);
        } else {
            cur = 0;
        }
    }
    best
}

fn run_len(line: &[char], at: usize, c: char) -> usize {
    line[at..].iter().take_while(|&&x| x == c).count()
}

/// 이 마커가 **열 수 있는가**(CommonMark 의 좌측 flanking).
///
/// `None` 은 블록의 끝(또는 시작)이고 공백처럼 다룬다. 줄 끝에서 다음 글자가 없는 것과
/// 다음 줄이 이어지는 것은 같은 판정을 받아야 한다 — 그래야 wrap 이 결과를 바꾸지 않는다.
///
/// # 닫는 쪽은 왜 우측 flanking 이 아닌가
///
/// CommonMark 은 **앞이 구두점이고 뒤가 글자면 닫지 못하게** 한다. 한국어 출력이 거기
/// 정면으로 걸린다 — 강조 끝에 조사가 붙고 그 앞이 구두점인 모양이 흔하기 때문이다.
///
/// ```text
/// **끝.**이라서     **(중요)**이다     **`코드`**였다
/// ```
///
/// 이 규칙을 그대로 따르면 셋 다 닫히지 못하고 **강조가 블록 끝까지 번져 뒤의 무관한
/// 텍스트를 삼킨다.** 우리 목적은 스펙 준수가 아니라 복구다. 그래서 닫는 판정은
/// "같은 종류가 열려 있고 앞이 공백이 아니면 닫는다" 하나로 간다. 앞이 공백인 경우를
/// 빼는 것이 핵심인데, 그게 줄 첫머리로 밀려난 **여는** 마커이고 거기서 닫으면
/// 범위가 뒤집히기 때문이다(`DESIGN.md`).
fn can_open(prev: Option<char>, next: Option<char>) -> bool {
    // 앞이 글자·숫자가 아니면(공백, 구두점, 그리고 `①`·`🔥` 같은 기호) 열 수 있다.
    // CommonMark 는 유니코드 구두점만 치지만, LLM 은 항목 머리에 기호를 붙인다 —
    // `①**"주간 졸림"**` 을 못 열면 닫는 쪽만 글자로 남는다(실측). `①` 은 유니코드로는
    // 숫자(No)라 `is_alphanumeric` 에 걸린다 — 글자는 알파벳과 ASCII 숫자만 친다.
    next.is_some_and(|n| {
        !n.is_whitespace() && (!is_punct(n) || prev.is_none_or(|p| !is_word_char(p)))
    })
}

/// 여는 괄호·따옴표 — 바로 뒤의 마커는 닫는 자리가 아니라 여는 자리다. ASCII `"`·`'` 는
/// 여닫는 모양이 같아 가르지 못하므로 넣지 않는다.
fn is_opening_bracket(c: char) -> bool {
    matches!(c, '(' | '[' | '{' | '「' | '『' | '（' | '【' | '《' | '“' | '‘')
}

/// 강조 마커 앞뒤의 "글자". 알파벳(한글 포함)과 ASCII 숫자다 — `①` 같은 기호는 아니다.
fn is_word_char(c: char) -> bool {
    c.is_alphabetic() || c.is_ascii_digit()
}

fn is_punct(c: char) -> bool {
    c.is_ascii_punctuation()
        || matches!(c,
            '，' | '。' | '、' | '！' | '？' | '；' | '：' | '·' | '…' | '—' | '～'
            | '「' | '」' | '『' | '』' | '（' | '）' | '【' | '】' | '《' | '》'
            | '“' | '”' | '‘' | '’')
}
