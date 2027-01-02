"""Turn the tab glyphs into what each platform draws them from.

usage: glyphs.py kotlin DIRECTORY
       glyphs.py drawables DIRECTORY OUT

Reads every SVG in DIRECTORY. `kotlin` prints one file, so that the shared view draws them without a
resource system. `drawables` writes an Android resource for each into OUT, `glyph_NAME.xml`, for what
Android draws outside the app.

Only what the glyphs use is understood: paths and circles, filled or stroked. Anything else stops the
build rather than being dropped.
"""

import dataclasses
import pathlib
import sys
import xml.etree.ElementTree as ET
from xml.sax.saxutils import quoteattr

SVG = '{http://www.w3.org/2000/svg}'
KNOWN = {'d', 'cx', 'cy', 'r', 'fill', 'fill-rule', 'stroke', 'stroke-width', 'stroke-linecap'}
GENERATED = 'Generated from `assets/tabs` by `infra/scripts/glyphs.py`. Not for editing.'


@dataclasses.dataclass(frozen=True)
class Shape:
    path: str
    filled: bool
    even_odd: bool
    # Zero when it has no stroke.
    stroke_width: float
    round_caps: bool


@dataclasses.dataclass(frozen=True)
class Glyph:
    name: str
    width: float
    height: float
    shapes: list[Shape]


def circle(cx: float, cy: float, r: float) -> str:
    """A circle as the two arcs a path draws it with."""
    return f'M{cx - r:g} {cy:g}a{r:g} {r:g} 0 1 0 {2 * r:g} 0a{r:g} {r:g} 0 1 0 {-2 * r:g} 0'


def read_shape(element: ET.Element, source: pathlib.Path) -> Shape:
    unknown = set(element.attrib) - KNOWN
    if unknown:
        sys.exit(f'{source}: cannot draw attributes {sorted(unknown)}')
    if element.tag == f'{SVG}path':
        path = element.attrib['d']
    elif element.tag == f'{SVG}circle':
        path = circle(*(float(element.attrib[key]) for key in ('cx', 'cy', 'r')))
    else:
        sys.exit(f'{source}: cannot draw <{element.tag.removeprefix(SVG)}>')
    stroked = element.attrib.get('stroke', 'none') != 'none'
    return Shape(
        path=path,
        filled=element.attrib.get('fill', '#000') != 'none',
        even_odd=element.attrib.get('fill-rule') == 'evenodd',
        stroke_width=float(element.attrib.get('stroke-width', '1')) if stroked else 0.0,
        round_caps=element.attrib.get('stroke-linecap') == 'round',
    )


def read_glyph(source: pathlib.Path) -> Glyph:
    root = ET.parse(source).getroot()
    left, top, width, height = (float(part) for part in root.attrib['viewBox'].split())
    if left or top:
        sys.exit(f'{source}: the viewBox must start at 0 0')
    return Glyph(source.stem, width, height, [read_shape(element, source) for element in root])


def kotlin_float(value: float) -> str:
    return f'{value:g}f'


def kotlin_shape(shape: Shape) -> str:
    if '"' in shape.path or '$' in shape.path:
        sys.exit(f'a path holds characters a Kotlin string cannot: {shape.path}')
    return (
        f'GlyphShape("{shape.path}", filled = {str(shape.filled).lower()}, '
        f'evenOdd = {str(shape.even_odd).lower()}, strokeWidth = {kotlin_float(shape.stroke_width)}, '
        f'roundCaps = {str(shape.round_caps).lower()})'
    )


def kotlin_entry(glyph: Glyph) -> str:
    size = f'{kotlin_float(glyph.width)}, {kotlin_float(glyph.height)}'
    shapes = ', '.join(kotlin_shape(shape) for shape in glyph.shapes)
    return f'"{glyph.name}" to GlyphData({size}, listOf({shapes})),'


def kotlin(glyphs: list[Glyph]) -> str:
    return '\n'.join(
        [
            f'// {GENERATED}',
            'package skeleton.ui',
            '',
            'internal val tabGlyphData: Map<String, GlyphData> =',
            '    mapOf(',
            *(f'        {kotlin_entry(glyph)}' for glyph in glyphs),
            '    )',
        ]
    )


def drawable_shape(shape: Shape) -> str:
    # Android goes by the opacity alone and puts in a colour of its own.
    attributes = {'pathData': shape.path}
    if shape.filled:
        attributes['fillColor'] = '#FFFFFF'
        attributes['fillType'] = 'evenOdd' if shape.even_odd else 'nonZero'
    if shape.stroke_width:
        attributes['strokeColor'] = '#FFFFFF'
        attributes['strokeWidth'] = f'{shape.stroke_width:g}'
        attributes['strokeLineCap'] = 'round' if shape.round_caps else 'butt'
    return f'  <path {" ".join(f"android:{key}={quoteattr(value)}" for key, value in attributes.items())}/>'


def drawable(glyph: Glyph) -> str:
    return '\n'.join(
        [
            f'<!-- {GENERATED} -->',
            '<vector xmlns:android="http://schemas.android.com/apk/res/android"',
            f'    android:width="{glyph.width:g}dp" android:height="{glyph.height:g}dp"',
            f'    android:viewportWidth="{glyph.width:g}" android:viewportHeight="{glyph.height:g}">',
            *(drawable_shape(shape) for shape in glyph.shapes),
            '</vector>\n',
        ]
    )


def main() -> None:
    match sys.argv[1:]:
        case ['kotlin', directory]:
            out = None
        case ['drawables', directory, to]:
            out = pathlib.Path(to)
        case _:
            sys.exit(__doc__)
    glyphs = [read_glyph(source) for source in sorted(pathlib.Path(directory).glob('*.svg'))]
    if not glyphs:
        sys.exit(f'no glyphs in {directory}')
    if out is None:
        print(kotlin(glyphs))
        return
    for glyph in glyphs:
        _ = (out / f'glyph_{glyph.name}.xml').write_text(drawable(glyph))


main()
