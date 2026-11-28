#!/usr/bin/env python3
"""Generates the watch face: res/raw/watchface.xml, res/values/strings.xml and the analog clock's PNGs.
Run: python3 -I tools/gen_face.py   (from the face/ folder)"""
import math, os, struct, zlib

THEMES = [  # id, name, accent, fill, soft
    ("lilac", "Lilac", "#ffd0bcff", "#ff3a2f5c", "#ffeaddff"),
    ("sky", "Sky", "#ff9ecaff", "#ff1f3a52", "#ffd0e4ff"),
    ("mint", "Mint", "#ff80d8c3", "#ff17403a", "#ffb5f1e1"),
    ("lime", "Lime", "#ffb6e27d", "#ff2e3f17", "#ffddf6b8"),
    ("amber", "Amber", "#ffffb86b", "#ff4a3010", "#ffffe0b8"),
    ("rose", "Rose", "#ffffa8c5", "#ff4d2236", "#ffffd9e6"),
    ("coral", "Coral", "#ffff8a80", "#ff4e1f1b", "#ffffd6d2"),
    ("white", "Mono", "#ffffffff", "#ff2b2b2b", "#ffe0e0e0"),
]
T = lambda i: f"[CONFIGURATION.theme.{i}]"
BAD, BAD_FILL = "#ffffb4ab", "#ff4a1f1b"

strings = {}
def s(key, text):
    strings[key] = text
    return key

def font(size, color, weight="BOLD"):
    return f'<Font family="SYNC_TO_DEVICE" size="{size}" weight="{weight}" color="{color}">'

def text_part(x, y, w, h, size, color, tmpl_expr, weight="BOLD"):
    return (f'<PartText x="{x}" y="{y}" width="{w}" height="{h}"><Text align="CENTER" ellipsis="TRUE">'
            f'{font(size, color, weight)}<Template>%s<Parameter expression="{tmpl_expr}" /></Template></Font></Text></PartText>')

def pill_bg(w, h, fill, stroke):
    r = h // 2
    return (f'<Condition><Expressions><Expression name="outline">[CONFIGURATION.pill_style] == "outline"</Expression></Expressions>'
            f'<Compare expression="outline"><PartDraw x="0" y="0" width="{w}" height="{h}"><RoundRectangle x="1" y="1" width="{w-2}" height="{h-2}" cornerRadiusX="{r}" cornerRadiusY="{r}"><Stroke color="{stroke}" thickness="3" cap="ROUND" /></RoundRectangle><Variant mode="AMBIENT" target="alpha" value="0" /></PartDraw></Compare>'
            f'<Default><PartDraw x="0" y="0" width="{w}" height="{h}"><RoundRectangle x="0" y="0" width="{w}" height="{h}" cornerRadiusX="{r}" cornerRadiusY="{r}"><Fill color="{fill}" /></RoundRectangle><Variant mode="AMBIENT" target="alpha" value="0" /></PartDraw></Default></Condition>')

def slot(slot_id, name, x, y, w, h, types, default_sys, default_type, primary, inner):
    kids = "".join(f'<Complication type="{t}">{inner[t]}</Complication>' for t in types)
    prov = f' primaryProvider="{primary[0]}" primaryProviderType="{primary[1]}"' if primary else ""
    return (f'<ComplicationSlot slotId="{slot_id}" name="{name}" displayName="{s("slot_" + name.lower(), name.replace("_", " ").title())}" x="{x}" y="{y}" width="{w}" height="{h}" supportedTypes="{" ".join(types)}" isCustomizable="TRUE">'
            f'<DefaultProviderPolicy defaultSystemProvider="{default_sys}" defaultSystemProviderType="{default_type}"{prov} />'
            f'<BoundingBox x="0" y="0" width="{w}" height="{h}" />{kids}</ComplicationSlot>')

def long_inner(w, h, text_color, sub_color, fill, stroke):
    return (pill_bg(w, h, fill, stroke)
            + text_part(22, 10, w - 44, 50, 34, text_color, "[COMPLICATION.TEXT]")
            + text_part(22, 58, w - 44, 34, 26, sub_color, "[COMPLICATION.TITLE]", "NORMAL"))

def short_inner(size, color):
    return (text_part(0, 10, size, 34, 30, color, "[COMPLICATION.TEXT]")
            + text_part(0, 44, size, 26, 20, color, "[COMPLICATION.TITLE]", "NORMAL"))

def build():
    L = []
    a = L.append
    a('<?xml version="1.0" encoding="utf-8"?>')
    a('<WatchFace width="450" height="450" clipShape="CIRCLE">')
    a('<Metadata key="CLOCK_TYPE" value="DIGITAL" /><Metadata key="PREVIEW_TIME" value="10:08:32" />')
    a('<UserConfigurations>')
    cols = "".join(f'<ColorOption id="{i}" displayName="{s("theme_" + t[0], t[1])}" colors="{t[2]} {t[3]} {t[4]}" />' for i, t in enumerate(THEMES))
    a(f'<ColorConfiguration id="theme" displayName="{s("cfg_theme", "Color")}" defaultValue="0">{cols}</ColorConfiguration>')
    a(f'<ListConfiguration id="layout" displayName="{s("cfg_layout", "Clock")}" defaultValue="stack">'
      f'<ListOption id="stack" displayName="{s("layout_stack", "Stacked")}" /><ListOption id="wide" displayName="{s("layout_wide", "Wide")}" />'
      f'<ListOption id="analog" displayName="{s("layout_analog", "Analog")}" /><ListOption id="analog_clean" displayName="{s("layout_analog_clean", "Analog, clean")}" /></ListConfiguration>')
    a(f'<ListConfiguration id="pill_style" displayName="{s("cfg_pill", "Pill style")}" defaultValue="filled">'
      f'<ListOption id="filled" displayName="{s("pill_filled", "Filled")}" /><ListOption id="outline" displayName="{s("pill_outline", "Outline")}" /></ListConfiguration>')
    a(f'<BooleanConfiguration id="date" displayName="{s("cfg_date", "Date")}" defaultValue="TRUE" />')
    a('</UserConfigurations>')
    a('<Scene backgroundColor="#ff000000">')
    # date
    date = ('<PartText x="0" y="84" width="450" height="34"><Text align="CENTER">'
            f'{font(26, T(2), "NORMAL")}<Template>%s %d %s<Parameter expression="[DAY_OF_WEEK_S]" /><Parameter expression="[DAY]" /><Parameter expression="[MONTH_S]" /></Template></Font></Text></PartText>')
    a(f'<BooleanConfiguration id="date"><BooleanOption id="TRUE">{date}</BooleanOption>'
      '<BooleanOption id="FALSE"><Group name="nodate" x="0" y="0" width="1" height="1" /></BooleanOption></BooleanConfiguration>')
    # clocks: one Group per option (an option holds a single element)
    G = lambda n, inner: f'<Group name="{n}" x="0" y="0" width="450" height="450">{inner}</Group>'
    stack = G("stack", '<DigitalClock x="100" y="108" width="250" height="90"><TimeText format="hh" hourFormat="SYNC_TO_DEVICE" x="0" y="0" width="250" height="90" align="CENTER">'
              f'{font(92, T(0))}</Font></TimeText></DigitalClock>'
              '<DigitalClock x="100" y="186" width="250" height="90"><TimeText format="mm" x="0" y="0" width="250" height="90" align="CENTER">'
              f'{font(92, "#ffffffff")}</Font></TimeText></DigitalClock>')
    wide = G("wide", '<DigitalClock x="0" y="150" width="450" height="110"><TimeText format="hh:mm" hourFormat="SYNC_TO_DEVICE" x="0" y="0" width="450" height="110" align="CENTER">'
             f'{font(98, "#ffffffff")}</Font></TimeText></DigitalClock>')
    hands = ('<AnalogClock x="125" y="84" width="200" height="200">'
             f'<HourHand resource="hand_hour" x="0" y="0" width="200" height="200" tintColor="{T(2)}" />'
             f'<MinuteHand resource="hand_minute" x="0" y="0" width="200" height="200" tintColor="{T(0)}" /></AnalogClock>')
    analog = G("analog", '<PartImage x="125" y="84" width="200" height="200"><Image resource="dial" /></PartImage>' + hands)
    clean = G("analog_clean", hands)
    a('<ListConfiguration id="layout">'
      f'<ListOption id="stack">{stack}</ListOption><ListOption id="wide">{wide}</ListOption><ListOption id="analog">{analog}</ListOption><ListOption id="analog_clean">{clean}</ListOption></ListConfiguration>')
    # slots
    a(slot(0, "NEXT_LESSON", 62, 288, 326, 96, ["LONG_TEXT", "SHORT_TEXT"], "NEXT_EVENT", "LONG_TEXT",
           ("be.smplanner.watch/be.smplanner.watch.LessonComplicationService", "LONG_TEXT"),
           {"LONG_TEXT": long_inner(326, 96, T(2), T(0), T(1), T(0)), "SHORT_TEXT": long_inner(326, 96, T(2), T(0), T(1), T(0)).replace("[COMPLICATION.TEXT]", "[COMPLICATION.TEXT]")}))
    a(slot(1, "ABSENT_TEACHERS", 115, 18, 220, 58, ["LONG_TEXT", "SHORT_TEXT"], "DAY_AND_DATE", "SHORT_TEXT",
           ("be.smplanner.watch/be.smplanner.watch.AbsentComplicationService", "LONG_TEXT"),
           {"LONG_TEXT": pill_bg(220, 58, BAD_FILL, BAD) + text_part(14, 6, 192, 46, 28, BAD, "[COMPLICATION.TEXT]"),
            "SHORT_TEXT": pill_bg(220, 58, BAD_FILL, BAD) + text_part(14, 6, 192, 46, 28, BAD, "[COMPLICATION.TEXT]")}))
    a(slot(2, "LEFT", 18, 168, 80, 80, ["SHORT_TEXT"], "WATCH_BATTERY", "SHORT_TEXT", None, {"SHORT_TEXT": short_inner(80, T(2))}))
    a(slot(3, "RIGHT", 352, 168, 80, 80, ["SHORT_TEXT"], "STEP_COUNT", "SHORT_TEXT", None, {"SHORT_TEXT": short_inner(80, T(2))}))
    a('</Scene></WatchFace>')
    return "\n".join(L)

# ---- the analog clock's pictures (white, tinted by the face): 4x supersampled, anti-aliased
def png(path, size, draw):
    k = 4
    big = [[0.0] * (size * k) for _ in range(size * k)]
    draw(big, size * k)
    raw = bytearray()
    for y in range(size):
        raw.append(0)
        for x in range(size):
            v = sum(big[y * k + j][x * k + i] for j in range(k) for i in range(k)) / (k * k)
            a = int(round(255 * v))
            raw += bytes((255, 255, 255, a))
    def chunk(t, d):
        c = struct.pack(">I", len(d)) + t + d
        return c + struct.pack(">I", zlib.crc32(t + d) & 0xffffffff)
    data = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(bytes(raw), 9)) + chunk(b"IEND", b"")
    open(path, "wb").write(data)

def rrect(g, n, x0, y0, x1, y1, r):
    for y in range(int(y0), int(y1) + 1):
        for x in range(int(x0), int(x1) + 1):
            cx, cy = min(max(x, x0 + r), x1 - r), min(max(y, y0 + r), y1 - r)
            if (x - cx) ** 2 + (y - cy) ** 2 <= r * r and 0 <= x < n and 0 <= y < n:
                g[y][x] = 1.0

def hand(width, length, tail):
    def draw(g, n):
        c = n / 2
        rrect(g, n, c - width * 2, c - length * 4, c + width * 2, c + tail * 4, width * 2)
    return draw

def dial(g, n):
    c = n / 2
    for i in range(12):
        ang = i * math.pi / 6
        big = i % 3 == 0
        r0, r1, w = (n * 0.44, n * 0.5 - 4, 6 if big else 3)
        for step in range(int(r0), int(r1)):
            for dw in range(-w, w + 1):
                x = int(c + math.sin(ang) * step + math.cos(ang) * dw)
                y = int(c - math.cos(ang) * step + math.sin(ang) * dw)
                if 0 <= x < n and 0 <= y < n:
                    g[y][x] = 1.0

if __name__ == "__main__":
    os.makedirs("res/raw", exist_ok=True)
    os.makedirs("res/drawable-nodpi", exist_ok=True)
    xml = build()
    open("res/raw/watchface.xml", "w").write(xml)
    strings["face_name"] = "Smart Planner"
    res = "".join(f'    <string name="{k}">{v}</string>\n' for k, v in strings.items())
    os.makedirs("res/values", exist_ok=True)
    open("res/values/strings.xml", "w").write('<?xml version="1.0" encoding="utf-8"?>\n<resources>\n' + res + "</resources>\n")
    png("res/drawable-nodpi/hand_hour.png", 200, hand(5, 52, 8))
    png("res/drawable-nodpi/hand_minute.png", 200, hand(3.5, 84, 10))
    png("res/drawable-nodpi/dial.png", 200, dial)
    print("generated", len(xml), "bytes of xml,", len(strings), "strings")
