#!/usr/bin/env python3
"""Puts screenshots side by side. usage: sheet.py <folder> <output.png> <names...>"""
import sys, gi
gi.require_version('GdkPixbuf', '2.0')
from gi.repository import GdkPixbuf as P
d, out, *names = sys.argv[1:]
s = P.Pixbuf.new(P.Colorspace.RGB, False, 8, 1520, 512 * ((len(names) + 1) // 2)); s.fill(0x888888ff)
for i, n in enumerate(names):
    try: p = P.Pixbuf.new_from_file_at_scale(f'{d}/{n}.png', 755, 505, True)
    except Exception: continue
    p.copy_area(0, 0, p.get_width(), p.get_height(), s, i % 2 * 765, i // 2 * 512)
s.savev(out, 'png', [], [])
