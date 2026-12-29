#!/usr/bin/env python3
"""Makes the files that turn a position into a place name, and the two small maps.

    python3 server/places/build.py <folder with the sources>

Only needed when borders or names change. The sources:

- Japan: N03-21_210101.json (data/municipality/geojson/s0010) and prefectures.json (.../s0001) of
  https://github.com/smartnews-smri/japan-topography, made from 国土数値情報（行政区域データ）,
  国土交通省.
- The world: ne_50m_admin_0_countries, ne_10m_populated_places and ne_110m_land (geojson/) of
  https://github.com/nvkelso/natural-earth-vector, Natural Earth, public domain.
"""

import json
import math
import pathlib
import struct
import sys

SOURCES = pathlib.Path(sys.argv[1])
HERE = pathlib.Path(__file__).parent
MAPS = HERE.parent.parent / "public" / "maps"
# Steps of about 11 metres.
SCALE = 10_000
# What people say, where the source has the formal name.
COUNTRY_NAMES = {
    "CN": "中国",
    "KP": "北朝鮮",
    "KR": "韓国",
    "ML": "マリ",
    "MN": "モンゴル",
    "TH": "タイ",
    "TW": "台湾",
    "US": "アメリカ",
    "ZA": "南アフリカ",
}


def load(name):
    return json.loads((SOURCES / name).read_text())["features"]


def rings(feature):
    shape = feature["geometry"]
    polygons = shape["coordinates"] if shape["type"] == "MultiPolygon" else [shape["coordinates"]]
    return [ring for polygon in polygons for ring in polygon]


def number(value):
    """A whole number in as few bytes as it takes, small ones in one."""
    value = value * 2 if value >= 0 else -value * 2 - 1
    out = bytearray()
    while value >= 0x80:
        out.append(value & 0x7F | 0x80)
        value >>= 7
    return bytes(out) + bytes([value])


def text(value):
    raw = value.encode()
    return number(len(raw)) + raw


def areas(named):
    """For each area its name and its outlines, each point as the step from the one before."""
    out = bytearray(number(len(named)))
    for name, outlines in named:
        out += text(name) + number(len(outlines))
        for ring in outlines:
            points = []
            for lon, lat in ring:
                point = (round(lon * SCALE), round(lat * SCALE))
                if not points or points[-1] != point:
                    points.append(point)
            out += number(len(points))
            before = (0, 0)
            for point in points:
                out += number(point[0] - before[0]) + number(point[1] - before[1])
                before = point
    return bytes(out)


def municipality(properties):
    prefecture, group, name = (properties[f"N03_00{i}"] for i in (1, 3, 4))
    if not name or name == "所属未定地":
        return prefecture
    if group == "浜松市":
        # Its wards were drawn anew in 2024.
        return f"{prefecture} {group}"
    # A ward goes with its city. A 郡 is left out, as in everyday addresses.
    return f"{prefecture} {group if group and group.endswith('市') else ''}{name}"


japan = {}
for feature in load("N03-21_210101.json"):
    japan.setdefault(municipality(feature["properties"]), []).extend(rings(feature))
(HERE / "japan.bin").write_bytes(areas(list(japan.items())))

countries, codes = [], []
for feature in load("ne_50m_admin_0_countries.geojson"):
    p = feature["properties"]
    if p["ADM0_A3"] == "JPN":
        continue
    codes.append(p["ADM0_A3"])
    countries.append((COUNTRY_NAMES.get(p["ISO_A2_EH"], p["NAME_JA"]), rings(feature)))
(HERE / "countries.bin").write_bytes(areas(countries))

cities = []
for feature in load("ne_10m_populated_places.geojson"):
    p = feature["properties"]
    if p["ADM0_A3"] in codes:
        lon, lat = feature["geometry"]["coordinates"]
        cities.append((p["NAME_JA"], codes.index(p["ADM0_A3"]), round(lon * SCALE), round(lat * SCALE)))
out = bytearray(number(len(cities)))
for name, country, lon, lat in cities:
    out += text(name) + number(country) + number(lon) + number(lat)
(HERE / "cities.bin").write_bytes(bytes(out))


def draw(name, features, west, east, south, north, stretch, width, digits):
    """A map on which a position is a share of the width and the height (see src/utils/maps.ts)."""
    height = round(width * (north - south) / ((east - west) * stretch))
    path = []
    for feature in features:
        for ring in rings(feature):
            points = []
            for lon, lat in ring:
                x = round((lon - west) / (east - west) * width, digits)
                y = round((north - lat) / (north - south) * height, digits)
                if not points or points[-1] != (x, y):
                    points.append((x, y))
            # A speck smaller than this cannot be seen.
            if len(points) > 3:
                path.append("M" + " ".join(f"{x:g},{y:g}" for x, y in points) + "Z")
    (MAPS / name).write_text(
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}">'
        f'<path fill="#d9c9ae" stroke="#fffdf8" stroke-width="{width / 800:g}" '
        f'stroke-linejoin="round" fill-rule="evenodd" d="{"".join(path)}"/></svg>\n'
    )


MAPS.mkdir(exist_ok=True)
draw("japan.svg", load("prefectures.json"), 122.5, 148.5, 24, 46, math.cos(math.radians(36)), 800, 1)
draw("world.svg", load("ne_110m_land.geojson"), -180, 180, -58, 84, 0.8, 800, 1)
