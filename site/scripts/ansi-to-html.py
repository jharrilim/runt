#!/usr/bin/env python3
"""Turns runt's coloured output into the HTML block the docs use.

    CLICOLOR_FORCE=1 runt deploy --help 2>&1 | python3 scripts/ansi-to-html.py

Paste the result into a docs page in place of a plain code block. The
classes it uses (c-header, c-literal, ...) are styled in src/styles/global.css.
"""
import html
import re
import sys

# (bold, colour code) -> the style runt gives that kind of text.
STYLES = {
    (True, "33"): "header",
    (True, "32"): "literal",
    (False, "36"): "placeholder",
    (True, "31"): "error",
    (False, "33"): "invalid",
    (False, "32"): "valid",
}


def parts(line):
    """Splits a line into [text, style] runs. Plain text has style None."""
    runs, bold, colour = [], False, None
    for token in re.split(r"(\x1b\[[0-9;]*m)", line):
        if not token:
            continue
        escape = re.fullmatch(r"\x1b\[([0-9;]*)m", token)
        if escape:
            for code in (escape.group(1) or "0").split(";"):
                if code in ("0", ""):
                    bold, colour = False, None
                elif code == "1":
                    bold = True
                elif code in ("31", "32", "33", "36"):
                    colour = code
                else:
                    sys.exit(f"ansi-to-html: unknown escape code {code}")
            continue
        style = None
        if colour and token.strip():
            style = STYLES.get((bold, colour))
            if style is None:
                sys.exit(f"ansi-to-html: no style for bold={bold} colour={colour}")
        if runs and runs[-1][1] == style:
            runs[-1][0] += token
        else:
            runs.append([token, style])
    return runs


def to_html(text):
    lines = []
    for line in text.rstrip("\n").split("\n"):
        rendered = ""
        for run, style in parts(line):
            escaped = html.escape(run, quote=False)
            rendered += f'<span class="c-{style}">{escaped}</span>' if style else escaped
        lines.append(rendered)
    return '<pre class="terminal"><code>' + "\n".join(lines) + "</code></pre>"


def plain(text):
    return re.sub(r"\x1b\[[0-9;]*m", "", text)


if __name__ == "__main__":
    print(to_html(sys.stdin.read()))
