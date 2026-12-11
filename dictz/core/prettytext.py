"""Plain-text articles made readable (0.3.1; first in dictz-mobile 0.3.0 / 0.3.2).

A dictionary that has no HTML gets its pronunciations, parts of speech, sense
numbers, labels, examples and remarks marked with the ``dz-*`` classes the
dictz-data dictionaries use, so the article view colours them like the rest.
Same output as ``dictz-rs/src/pretty.rs`` (checked by
``tests/test_prettytext.py`` against the same expected strings).
"""

from __future__ import annotations

from xml.sax.saxutils import escape as _esc

# Grammar abbreviations a plain-text dictionary writes as words of their own.
ABBREVIATIONS = frozenset(
    ["n", "v", "vt", "vi", "adj", "adv", "prep", "conj", "pron", "interj", "int", "num", "art", "aux", "pl", "sing", "sg", "abbr", "attr", "pred", "phr", "esp", "usu", "fig", "colloq", "inf", "obs", "arch", "dial", "tech", "med", "bot", "zool", "chem", "phys", "math", "mus", "law", "mil", "naut", "isim", "sıfat", "fiil", "zarf", "edat", "bağlaç", "zamir", "ünlem", "mec", "esk", "hlk", "argo", "subst", "adjektiv", "verb", "adverb", "präp", "konj", "nm", "nf", "vtr", "vpr", "loc"]
)

# Letters that only IPA uses: a ``/…/`` or ``[…]`` holding one is a pronunciation.
IPA_CHARS = "ˈˌːˑəɚɝɪʊʃʒθðŋɑɒɔæɛɜʌɐɹɾɻʔɡχɣβɲʎʁøœɯɨʉɘɵɤʏʝçɕʑʂʐɳɭʋɰʕħɦ"

_LABELS = ("syn:", "ant:", "see also:", "see:", "cf.", "syn.", "ant.")
_EXAMPLES = ("e.g.", "eg.", "ex.", "ex:", "example:", "örnek:", "beispiel:", "z.b.","“", '"', "«")


def _digit(c: str) -> bool:
    return "0" <= c <= "9"


def _lower_ascii(c: str) -> bool:
    return "a" <= c <= "z"


def _line(line: str) -> str:
    cs = line
    n = len(cs)
    out: list[str] = []
    i = 0
    # a sense number: "1.", "2)", "a)", "IV."
    lead = len(cs) - len(cs.lstrip())
    j = lead
    while j < n and j - lead < 4 and (_digit(cs[j]) or (j == lead and _lower_ascii(cs[j]))):
        j += 1
    if j > lead and j < n and cs[j] in ".)" and j + 1 < n and cs[j + 1].isspace():
        out.append(_esc(cs[:lead]))
        out.append(f'<b class="dz-num">{_esc(cs[lead : j + 1])}</b>')
        i = j + 1
    rest = cs[i:]
    low = rest.lstrip().lower()
    for lab in _LABELS:
        if low.startswith(lab):
            at = len(rest) - len(rest.lstrip())
            k = at + len(lab)
            out.append(_esc(rest[:at]))
            out.append(f'<b class="dz-lab">{_esc(rest[at:k])}</b>')
            i += k
            break
    example = any(low.startswith(m) for m in _EXAMPLES)
    while i < n:
        c = cs[i]
        at_word = i == 0 or cs[i - 1].isspace() or cs[i - 1] in ";:,("
        # "2)" / "3." inside a line
        if at_word and _digit(c):
            k = i
            while k < n and k - i < 2 and _digit(cs[k]):
                k += 1
            if k < n and cs[k] in ")." and k + 1 < n and cs[k + 1].isspace() and i > 0:
                out.append(f'<b class="dz-num">{_esc(cs[i : k + 1])}</b>')
                i = k + 1
                continue
        # n. / adj. / vt. … as a word of its own
        if at_word and c.isalpha():
            k = i
            while k < n and k - i < 7 and cs[k].isalpha():
                k += 1
            ends = k + 1 >= n or cs[k + 1].isspace() or cs[k + 1] in ",;"
            if k < n and cs[k] == "." and ends and cs[i:k].lower() in ABBREVIATIONS:
                out.append(f'<i class="dz-pos">{_esc(cs[i : k + 1])}</i>')
                i = k + 1
                continue
        # a short remark in parentheses
        if c == "(":
            k = cs.find(")", i + 1, i + 1 + 80)
            if k != -1:
                whole = cs[i : k + 1]
                if not any(x in IPA_CHARS for x in whole):
                    out.append(f'<span class="dz-paren">{_esc(whole)}</span>')
                    i = k + 1
                    continue
        close = {"/": "/", "[": "]", "<": ">"}.get(c)
        if close:
            k = cs.find(close, i + 1, i + 1 + 60)
            if k != -1:
                inner = cs[i + 1 : k]
                whole = cs[i : k + 1]
                if c != "<" and inner and any(x in IPA_CHARS for x in inner):
                    out.append(f'<span class="dz-ipa">{_esc(whole)}</span>')
                    i = k + 1
                    continue
                if c == "<" and inner and len(inner) <= 14 and all(x.isalpha() or x in " ,." for x in inner):
                    out.append(f'<i class="dz-pos">{_esc(inner.strip())}</i>')
                    i = k + 1
                    continue
        out.append(_esc(c))
        i += 1
    html = "".join(out)
    return f'<div class="dz-ex"><i>{html}</i></div>' if example else html


def pretty_text(defi: str) -> str:
    """A plain-text article as HTML with its parts marked; the rest escaped,
    lines kept with ``<br>`` (none right after a block)."""
    parts = [_line(line) for line in defi.split("\n")]
    s = []
    for n, part in enumerate(parts):
        if n > 0 and not parts[n - 1].endswith("</div>"):
            s.append("<br>")
        s.append(part)
    return "".join(s)
