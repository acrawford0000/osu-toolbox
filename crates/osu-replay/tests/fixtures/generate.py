"""Regenerate small, synthetic test inputs with Python's independent liblzma codec."""

import lzma
from pathlib import Path


def fixture(name: str, data: bytes, *, known_size: bool = False) -> None:
    encoded = lzma.compress(data, format=lzma.FORMAT_ALONE, preset=1)
    if known_size:
        encoded = encoded[:5] + len(data).to_bytes(8, "little") + encoded[13:]
    Path(__file__).with_name(name + ".lzma").write_bytes(encoded)


fixture(
    "stable",
    b"0|256|-500|0,-1|256|-500|0,-99|10.25|30|0,100|12|32|5,"
    b"0|14|33|0,2.5|15|34|3,-1|50|80|0,4.8|90|120|10,-12345|0|0|-99,",
)
fixture("mania", b"0|256|-500|0,0|256|-500|0,42|524291|0|0,300000|0|0|0", known_size=True)
fixture(
    "details",
    b'{"online_id":9007199254740993,"mods":[{"acronym":"NC","settings":{"speed_change":1.25}},'
    b'{"acronym":"DA","settings":{"circle_size":4.2}},{"acronym":"ZZ"}],'
    b'"statistics":{"Great":9,"Miss":1},"maximum_statistics":{"Great":10},'
    b'"pauses":[1100,2600],"extra":"future"}',
    known_size=True,
)
fixture("seeds", b"-12345|0|0|1")
fixture("nonfinite", b"12|NaN|0|1")
fixture("duplicate", b"1|1|1|1,-12345|0|0|1,100|15|25|0")
fixture("too_long", b"1|1|1|1," + b"1" * 200)
fixture("too_late", b"21600000|10|20|1,1|1|2|3")
fixture("too_many", b"0|1|1|1," * 500001)
fixture("too_deep", b'{"mods":' + b"[" * 24 + b"]" * 24 + b"}")
fixture("too_big", b" " * 262144 + b"{}")
fixture("bad_rate", b'{"mods":[{"acronym":"DT","settings":{"speed_change":0}}]}')
fixture("no_mod_field", b'{"statistics":{"Great":9}}')
fixture("empty_mods", b'{"mods":[]}')
fixture("hidden", b'{"mods":[{"acronym":"HD"}]}')
fixture("daycore", b'{"mods":[{"acronym":"DC"}]}')
fixture("dense", b"4|1|2|5,4|3|4|0,4|5|6|10,4|7|8|0," * 75000)
fixture("catch_motion", b"0|256|-500|0,0|10|0|0,10|15.25|0|1,10|24.75|0|0")
fixture("variable", b'{"mods":[{"acronym":"WU"}]}')
