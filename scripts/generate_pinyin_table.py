#!/usr/bin/env python3
"""Generate the compact Han -> pinyin table used by flickdash-core.

Usage:
    python3 scripts/generate_pinyin_table.py <Unihan_Readings.txt> <out.rs>

Data source: the Unicode Unihan database (Unihan_Readings.txt, field
kHanyuPinlu / kXHC1983 / kTGHZ2013 / kMandarin), redistributed under the
Unicode Terms of Use (https://www.unicode.org/terms_of_use.html).

Coverage: the 6763 Han characters of GB2312 level 1 (3755) and level 2
(3008), which covers essentially every simplified-Chinese application name.
Each character keeps at most three distinct tone-less readings, ordered from
the most frequent reading to rarer ones:

  1. kHanyuPinlu  - ordered by corpus frequency counts.
  2. kMandarin    - primary modern Mandarin reading.
  3. kXHC1983     - Xiandai Hanyu Cidian order.
  4. kTGHZ2013    - Tongyong Guifan Hanzi Zidian order.

Sources are consulted in the order above, so the modern reading always comes
first; dictionary fields only contribute extra alternative readings (and the
sole reading of a character that has no frequency data).
"""

import sys
import unicodedata

NONE = 0xFFFF
MAX_READINGS = 3
FIRST_CODEPOINT = 0x4E00
LAST_CODEPOINT = 0x9FFF


def gb2312_han_characters():
    """Every Han character encoded by GB2312 levels 1 and 2, in code point order."""
    found = set()
    for row in range(16, 88):
        for column in range(1, 95):
            try:
                character = bytes([0xA0 + row, 0xA0 + column]).decode("gb2312")
            except UnicodeDecodeError:
                continue
            if len(character) != 1:
                continue
            if FIRST_CODEPOINT <= ord(character) <= LAST_CODEPOINT:
                found.add(character)
    return sorted(found)


def strip_tone(value):
    """'lv̌' -> 'lv': drop tone marks, spell u-umlaut the way IMEs do."""
    plain = []
    for char in value.strip().lower():
        if char in "\u00fc\u01d8\u01da\u01dc":
            plain.append("v")
            continue
        decomposed = unicodedata.normalize("NFD", char)
        plain.extend(
            part for part in decomposed if unicodedata.category(part) != "Mn"
        )
    return "".join(plain)


def parse_field(line, field):
    parts = line.rstrip("\n").split("\t")
    if len(parts) != 3 or parts[1] != field:
        return None
    return parts[0], parts[2]


def readings_from_pinlu(value):
    ordered = []
    for entry in value.split():
        syllable, _, _ = entry.partition("(")
        ordered.append(strip_tone(syllable))
    return ordered


def readings_from_dictionary(value):
    ordered = []
    for entry in value.split():
        _, _, syllable = entry.partition(":")
        if syllable:
            ordered.append(strip_tone(syllable))
    return ordered


def readings_from_mandarin(value):
    return [strip_tone(part) for part in value.split()]


def load(path):
    pinlu = {}
    xhc = {}
    tghz = {}
    mandarin = {}
    with open(path, encoding="utf-8") as handle:
        for line in handle:
            if line.startswith("#") or not line.startswith("U+"):
                continue
            for field, target, parse in (
                ("kHanyuPinlu", pinlu, readings_from_pinlu),
                ("kXHC1983", xhc, readings_from_dictionary),
                ("kTGHZ2013", tghz, readings_from_dictionary),
                ("kMandarin", mandarin, readings_from_mandarin),
            ):
                parsed = parse_field(line, field)
                if parsed is None:
                    continue
                codepoint, value = parsed
                readings = parse(value)
                if readings:
                    target[int(codepoint[2:], 16)] = readings
    return pinlu, xhc, tghz, mandarin


def spellings(syllable):
    """'lv' also answers to the 'lu' spelling most IMEs accept."""
    variants = [syllable]
    if syllable.endswith("v"):
        variants.append(syllable[:-1] + "u")
    return variants


def build(pinlu, xhc, tghz, mandarin, characters):
    table = []
    syllables = []
    index = {}

    def syllable_id(value):
        if value not in index:
            index[value] = len(syllables)
            syllables.append(value)
        return index[value]

    for character in characters:
        codepoint = ord(character)
        ordered = []
        for source in (
            pinlu.get(codepoint),
            mandarin.get(codepoint),
            xhc.get(codepoint),
            tghz.get(codepoint),
        ):
            if not source:
                continue
            for syllable in source:
                for variant in spellings(syllable):
                    if variant and variant not in ordered:
                        ordered.append(variant)
        ordered = ordered[:MAX_READINGS]
        if not ordered:
            continue
        ids = [syllable_id(value) for value in ordered]
        ids += [NONE] * (MAX_READINGS - len(ids))
        table.append((codepoint, ids))
    return table, syllables


def emit_array(name, values, per_line, out):
    out.write("pub(super) const %s: &[u16] = &[\n" % name)
    for start in range(0, len(values), per_line):
        chunk = values[start : start + per_line]
        out.write(
            "    " + "".join("0x%04x," % value for value in chunk) + "\n"
        )
    out.write("];\n")


def main():
    if len(sys.argv) != 3:
        raise SystemExit(__doc__)
    source, destination = sys.argv[1], sys.argv[2]
    pinlu, xhc, tghz, mandarin = load(source)
    characters = gb2312_han_characters()
    table, syllables = build(pinlu, xhc, tghz, mandarin, characters)

    codepoints = []
    readings = []
    for codepoint, ids in table:
        codepoints.append(codepoint)
        readings.extend(ids)

    with open(destination, "w", encoding="utf-8") as out:
        out.write("// Generated by scripts/generate_pinyin_table.py. Do not edit.\n")
        out.write(
            "// Source: Unicode Unihan database (Unihan_Readings.txt), Unicode Terms of Use.\n"
        )
        out.write("// Coverage: %d GB2312 Han characters, %d distinct syllables.\n\n"
                  % (len(table), len(syllables)))
        out.write("pub(super) const NONE: u16 = 0x%04x;\n\n" % NONE)
        out.write("pub(super) const SYLLABLES: &[&str] = &[\n")
        for start in range(0, len(syllables), 8):
            chunk = syllables[start : start + 8]
            out.write("    " + " ".join('"%s",' % value for value in chunk) + "\n")
        out.write("];\n\n")
        out.write("/// Han code points covered by the table, in ascending order.\n")
        emit_array("CODEPOINTS", codepoints, 12, out)
        out.write("\n/// Up to three tone-less readings per code point, most common first.\n")
        out.write("/// `NONE` marks an unused slot.\n")
        emit_array("READINGS", readings, 8, out)
    print("wrote %s: %d characters, %d syllables" % (destination, len(table), len(syllables)))


if __name__ == "__main__":
    main()
