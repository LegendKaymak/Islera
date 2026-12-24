"""Draws the app's icon: the island with its edge light. Needs cairocffi and Pillow.
python packaging/windows/icon.py crates/app/res/islera.ico"""
import io, math, sys
import cairocffi as cairo
from PIL import Image

def rounded(c, x, y, w, h, r):
    c.new_sub_path()
    c.arc(x + w - r, y + r, r, -math.pi / 2, 0)
    c.arc(x + w - r, y + h - r, r, 0, math.pi / 2)
    c.arc(x + r, y + h - r, r, math.pi / 2, math.pi)
    c.arc(x + r, y + r, r, math.pi, 1.5 * math.pi)
    c.close_path()

def draw(n):
    s = cairo.ImageSurface(cairo.FORMAT_ARGB32, n, n)
    c = cairo.Context(s)
    c.scale(n / 64, n / 64)
    small = n <= 24
    rounded(c, 2, 2, 60, 60, 15)
    g = cairo.LinearGradient(0, 0, 64, 64)
    g.add_color_stop_rgb(0, .10, .17, .22); g.add_color_stop_rgb(1, .04, .07, .10)
    c.set_source(g); c.fill()
    x, y, w, h = (8, 19, 48, 26) if small else (11, 21, 42, 22)
    rounded(c, x, y, w, h, h / 2)
    c.set_source_rgba(1, 1, 1, .13); c.fill()
    g = cairo.LinearGradient(x, y, x + w, y + h)
    g.add_color_stop_rgb(0, .50, .83, 1); g.add_color_stop_rgb(1, 1, .61, .75)
    c.set_source(g); c.set_line_cap(cairo.LINE_CAP_ROUND); c.set_line_width(6 if small else 4)
    r = h / 2
    c.new_path(); c.move_to(x + w * .38, y); c.line_to(x + w - r, y)
    c.arc(x + w - r, y + r, r, -math.pi / 2, math.pi / 2)
    c.line_to(x + w * .3, y + h); c.stroke()
    b = io.BytesIO(); s.write_to_png(b); b.seek(0)
    return Image.open(b).convert("RGBA")

sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
ims = [draw(n) for n in sizes]
ims[-1].save(sys.argv[1], sizes=[(n, n) for n in sizes], append_images=ims[:-1])
if len(sys.argv) > 2:
    ims[-1].save(sys.argv[2])
