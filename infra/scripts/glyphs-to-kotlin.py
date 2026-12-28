"""Write the tab glyphs as Kotlin, so that the shared view draws them without a resource system.

usage: glyphs-to-kotlin.py DIRECTORY

Reads every SVG in DIRECTORY and prints one Kotlin file. Only what the glyphs use is understood:
paths and circles, filled or stroked. Anything else stops the build rather than being dropped.
"""

import pathlib
import sys
import xml.etree.ElementTree as ET

SVG = '{http://www.w3.org/2000/svg}'
KNOWN = {'d', 'cx', 'cy', 'r', 'fill', 'fill-rule', 'stroke', 'stroke-width', 'stroke-linecap'}


def number(value: float) -> str:
    """A Kotlin float literal."""
    return f'{value:g}f'


def circle(cx: float, cy: float, r: float) -> str:
    """A circle as the two arcs a path draws it with."""
    return f'M{cx - r:g} {cy:g}a{r:g} {r:g} 0 1 0 {2 * r:g} 0a{r:g} {r:g} 0 1 0 {-2 * r:g} 0'


def shape(element: ET.Element, source: pathlib.Path) -> str:
    """One element as a `GlyphShape(...)` expression."""
    unknown = set(element.attrib) - KNOWN
    if unknown:
        sys.exit(f'{source}: cannot draw attributes {sorted(unknown)}')
    if element.tag == f'{SVG}path':
        path = element.attrib['d']
    elif element.tag == f'{SVG}circle':
        path = circle(*(float(element.attrib[key]) for key in ('cx', 'cy', 'r')))
    else:
        sys.exit(f'{source}: cannot draw <{element.tag.removeprefix(SVG)}>')
    if '"' in path or '$' in path:
        sys.exit(f'{source}: a path holds characters a Kotlin string cannot')
    filled = element.attrib.get('fill', '#000') != 'none'
    even_odd = element.attrib.get('fill-rule') == 'evenodd'
    stroked = element.attrib.get('stroke', 'none') != 'none'
    width = float(element.attrib.get('stroke-width', '1')) if stroked else 0.0
    round_caps = element.attrib.get('stroke-linecap') == 'round'
    return (
        f'GlyphShape("{path}", filled = {str(filled).lower()}, '
        f'evenOdd = {str(even_odd).lower()}, strokeWidth = {number(width)}, '
        f'roundCaps = {str(round_caps).lower()})'
    )


def glyph(source: pathlib.Path) -> str:
    """One file as a `"name" to GlyphData(...)` entry."""
    root = ET.parse(source).getroot()
    left, top, width, height = (float(part) for part in root.attrib['viewBox'].split())
    if left or top:
        sys.exit(f'{source}: the viewBox must start at 0 0')
    shapes = ', '.join(shape(element, source) for element in root)
    return f'"{source.stem}" to GlyphData({number(width)}, {number(height)}, listOf({shapes})),'


def main() -> None:
    sources = sorted(pathlib.Path(sys.argv[1]).glob('*.svg'))
    if not sources:
        sys.exit(f'no glyphs in {sys.argv[1]}')
    print('// Generated from `assets/tabs` by `infra/scripts/glyphs-to-kotlin.py`. Not for editing.')
    print('package skeleton.ui')
    print()
    print('internal val tabGlyphData: Map<String, GlyphData> =')
    print('    mapOf(')
    for source in sources:
        print(f'        {glyph(source)}')
    print('    )')


main()
