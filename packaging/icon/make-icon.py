#!/usr/bin/env python3
"""Writes AppIcon.svg, and AppIcon-small.svg for the images of 16 and 32 pixels.

scripts/make-icon.sh runs this and makes the other icon files from them.
"""
import math
from pathlib import Path

GOLD = "#ffd23c"


def polygon(points):
    return "M" + "L".join(f"{x:.2f},{y:.2f}" for x, y in points) + "Z"


def tile():
    """A superellipse with exponent 5."""
    def axis(value):
        return 512 + 412 * math.copysign(abs(value) ** 0.4, value)
    angles = [2 * math.pi * i / 200 for i in range(200)]
    return polygon([(axis(math.cos(t)), axis(math.sin(t))) for t in angles])


def trace(points):
    return "M" + "L".join(f"{x},{y}" for x, y in points)


def icon(chip, pins, pin, traces, width, via, hole, shadow, dot):
    """A chip on a circuit board. `chip` is half its size; the traces go to vias."""
    c = 512
    parts = [
        '<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024">',
        "<defs>",
        f'<path id="tile" d="{tile()}"/>',
        '<clipPath id="in-tile"><use href="#tile"/></clipPath>',
        '<linearGradient id="green" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#2fc98a"/><stop offset="1" stop-color="#04724f"/></linearGradient>',
        '<linearGradient id="white" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#ffffff"/><stop offset="1" stop-color="#cdeee0"/></linearGradient>',
        '<linearGradient id="shine" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#fff" stop-opacity=".55"/><stop offset=".5" stop-color="#fff" stop-opacity="0"/></linearGradient>',
        '<filter id="blur-12" x="-20%" y="-20%" width="140%" height="140%" color-interpolation-filters="sRGB"><feGaussianBlur stdDeviation="12"/></filter>',
        '<filter id="blur-16" x="-30%" y="-30%" width="160%" height="160%" color-interpolation-filters="sRGB"><feGaussianBlur stdDeviation="16"/></filter>',
        "</defs>",
        '<use href="#tile" y="12" fill="#000" fill-opacity=".28" filter="url(#blur-12)"/>',
        '<use href="#tile" fill="url(#green)"/>',
        '<g clip-path="url(#in-tile)">',
    ]
    line = f'fill="none" stroke="{GOLD}" stroke-width="{width}" stroke-linecap="round" stroke-linejoin="round"'
    parts += [f'<path d="{trace(t)}" {line}/>' for t in traces]
    for t in traces:
        x, y = t[-1]
        if 100 < x < 924 and 100 < y < 924:
            parts.append(f'<circle cx="{x}" cy="{y}" r="{via}" fill="{GOLD}"/><circle cx="{x}" cy="{y}" r="{hole}" fill="#06704f"/>')
    if shadow:
        parts.append(f'<rect x="{c - chip}" y="{c - chip + 26}" width="{2 * chip}" height="{2 * chip}" rx="44" fill="#013d2a" fill-opacity=".55" filter="url(#blur-16)"/>')
    long, wide = pin
    for p in pins:
        for x, y, w, h in ((c - chip - long, c + p - wide / 2, long + 30, wide), (c + chip - 30, c + p - wide / 2, long + 30, wide),
                           (c + p - wide / 2, c - chip - long, wide, long + 30), (c + p - wide / 2, c + chip - 30, wide, long + 30)):
            parts.append(f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{wide * 0.3:.1f}" fill="#eafff6"/>')
    parts.append(f'<rect x="{c - chip}" y="{c - chip}" width="{2 * chip}" height="{2 * chip}" rx="44" fill="url(#white)"/>')
    parts.append(f'<circle cx="{c - chip + dot * 2.3:.1f}" cy="{c - chip + dot * 2.3:.1f}" r="{dot}" fill="#0a8a60"/>')
    parts += ["</g>", '<use href="#tile" fill="none" stroke="url(#shine)" stroke-width="4"/>', "</svg>"]
    return "\n".join(parts) + "\n"


folder = Path(__file__).parent
(folder / "AppIcon.svg").write_text(icon(
    chip=150, pins=(-93, 0, 93), pin=(52, 40), width=30, via=40, hole=17, shadow=True, dot=20,
    traces=[
        [(512, 330), (512, 90)],
        [(605, 330), (605, 270), (690, 185), (770, 185)],
        [(419, 330), (419, 285), (330, 196), (210, 196)],
        [(330, 419), (270, 419), (196, 345), (196, 320)],
        [(330, 512), (90, 512)],
        [(330, 605), (285, 605), (205, 685), (205, 800)],
        [(419, 694), (419, 745), (335, 829)],
        [(512, 694), (512, 940)],
        [(605, 694), (605, 740), (690, 825), (815, 825)],
        [(694, 605), (750, 605), (828, 683)],
        [(694, 512), (940, 512)],
        [(694, 419), (745, 419), (828, 336)],
    ]))
(folder / "AppIcon-small.svg").write_text(icon(
    chip=190, pins=(-100, 100), pin=(76, 78), width=62, via=0, hole=0, shadow=False, dot=36,
    traces=[
        [(612, 280), (612, 80)], [(412, 280), (412, 80)], [(612, 740), (612, 950)], [(412, 740), (412, 950)],
        [(280, 412), (80, 412)], [(280, 612), (80, 612)], [(740, 412), (950, 412)], [(740, 612), (950, 612)],
    ]))
