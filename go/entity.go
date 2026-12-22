package mdwire

import (
	"strings"
	"unicode"
	"unicode/utf8"
)

// entities are the named references that are decoded. The full HTML list has 2,125 names; these are the ones a
// model writes to avoid `<` `>` `&` or quotes. Any other name stays as written. Same as the Rust side.
//
// entities 는 푸는 이름이다. HTML 전체 목록은 2,125개라, 모델이 `<` `>` `&` 와 따옴표를 피하려고 쓰는 것만
// 둔다. 나머지 이름은 쓴 그대로 남는다. 러스트 쪽과 같다.
var entities = [...]struct {
	name string
	char rune
}{{"&lt;", '<'}, {"&gt;", '>'}, {"&amp;", '&'}, {"&quot;", '"'}, {"&apos;", '\''}, {"&nbsp;", '\u00a0'}}

// entityMax is the longest reference entity reads: `&#1114111;`, `&#x10FFFF;`.
//
// entityMax 는 entity 가 읽는 가장 긴 참조다 — `&#1114111;`, `&#x10FFFF;`.
const entityMax = 10

// entity reads the reference s starts with and returns its character and length, or 0 when there is none.
// Numeric references follow CommonMark: up to 7 decimal or 6 hex digits. Control characters are left as written,
// because a decoded line break would split a block that is already laid out.
//
// entity 는 s 첫머리의 참조를 읽어 글자와 길이를 돌려준다. 없으면 길이가 0 이다. 숫자 참조는 CommonMark 를
// 따라 십진수 7자리, 십육진수 6자리까지다. 제어 문자는 쓴 그대로 둔다 — 줄바꿈을 풀면 이미 배치한 블록이 갈린다.
func entity(s []rune) (rune, int) {
	if len(s) < 2 || s[1] != '#' {
		for _, e := range entities {
			if startsWith(s, e.name) {
				return e.char, len(e.name)
			}
		}
		return 0, 0
	}
	from, radix, limit := entityDigits(s)
	n, i := rune(0), from
	for ; i < len(s); i++ {
		d := digitOf(s[i], radix)
		if d < 0 {
			break
		}
		if i == from+limit {
			return 0, 0
		}
		n = n*radix + d
	}
	if i == from || i >= len(s) || s[i] != ';' || !utf8.ValidRune(n) || unicode.IsControl(n) {
		return 0, 0
	}
	return n, i + 1
}

// entityDigits returns where the digits of a numeric reference start, their radix, and how many there may be.
//
// entityDigits 는 숫자 참조의 숫자가 시작하는 자리, 진법, 자릿수 상한이다.
func entityDigits(s []rune) (from int, radix rune, limit int) {
	if len(s) > 2 && (s[2] == 'x' || s[2] == 'X') {
		return 3, 16, 6
	}
	return 2, 10, 7
}

func digitOf(c, radix rune) rune {
	switch {
	case c >= '0' && c <= '9':
		return c - '0'
	case radix == 16 && c >= 'a' && c <= 'f':
		return c - 'a' + 10
	case radix == 16 && c >= 'A' && c <= 'F':
		return c - 'A' + 10
	}
	return -1
}

// lastAmp is the last `&` within the final n runes of s, or -1.
//
// lastAmp 는 s 의 끝 n 글자 안에서 마지막 `&` 의 자리다. 없으면 -1.
func lastAmp(s []rune, n int) int {
	for i := len(s) - 1; i >= max(0, len(s)-n); i-- {
		if s[i] == '&' {
			return i
		}
	}
	return -1
}

// entityTail is where a reference that may still be arriving starts, if s ends inside one, or -1. Streaming holds
// from there (safeCut): at most 9 characters, and `a & b` or `AT&T` is released on the next character.
//
// entityTail 은 s 가 아직 오고 있는 참조 안에서 끝날 때 그 참조의 시작 자리다. 아니면 -1. 스트리밍이 거기서부터
// 붙든다(safeCut) — 많아야 아홉 글자고, `a & b` · `AT&T` 는 다음 글자에서 풀린다.
func entityTail(s []rune) int {
	at := lastAmp(s, entityMax-1)
	if at < 0 {
		return -1
	}
	t := s[at:]
	if len(t) > 1 && t[1] == '#' {
		from, radix, limit := entityDigits(t)
		if len(t)-from > limit {
			return -1
		}
		for _, c := range t[from:] {
			if digitOf(c, radix) < 0 {
				return -1
			}
		}
		return at
	}
	for _, e := range entities {
		if len(t) < len(e.name) && strings.HasPrefix(e.name, string(t)) {
			return at
		}
	}
	return -1
}

// closedEntityTail is where the reference s ends with starts, or -1.
//
// closedEntityTail 은 s 가 참조 하나로 끝날 때 그 시작 자리다. 아니면 -1.
func closedEntityTail(s []rune) int {
	if len(s) == 0 || s[len(s)-1] != ';' {
		return -1
	}
	if at := lastAmp(s, entityMax); at >= 0 {
		if _, n := entity(s[at:]); n > 0 && at+n == len(s) {
			return at
		}
	}
	return -1
}

// decodeEntities returns s with its references decoded once. s itself is returned when there are none.
//
// decodeEntities 는 s 의 참조를 한 번 푼 글이다. 참조가 없으면 s 를 그대로 돌려준다.
func decodeEntities(s []rune) []rune {
	if indexRune(s, '&') < 0 {
		return s
	}
	out := make([]rune, 0, len(s))
	for i := 0; i < len(s); {
		if s[i] == '&' {
			if c, n := entity(s[i:]); n > 0 {
				out = append(out, c)
				i += n
				continue
			}
		}
		out = append(out, s[i])
		i++
	}
	return out
}
