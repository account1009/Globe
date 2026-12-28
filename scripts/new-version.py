#!/usr/bin/env python3
"""Gives Globe a new version, with what is new in it. usage: new-version.py <version, or "next" for the next bugfix version> <note>..."""
import datetime, glob, os, re, sys
from xml.sax.saxutils import escape
os.chdir(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
version, *notes = sys.argv[1:]
def edit(path, pattern, new):
    text = open(path).read(); text, count = re.subn(pattern, lambda _: new, text, count=1, flags=re.M)
    assert count == 1, f'{path} has no {pattern}'
    open(path, 'w').write(text)
have = re.search(r'^version = "(.*)"', open('Cargo.toml').read(), re.M)[1]
if version == 'next': version = '{}.{}'.format(have.rpartition('.')[0], int(have.rpartition('.')[2]) + 1)
assert notes and re.fullmatch(r'\d+\.\d+\.\d+', version) and [*map(int, version.split('.'))] > [*map(int, have.split('.'))], __doc__
edit('Cargo.toml', r'^version = ".*"', f'version = "{version}"')
edit('Cargo.lock', r'^name = "globe"\nversion = ".*"', f'name = "globe"\nversion = "{version}"')
items = ''.join(f'          <li>{escape(note)}</li>\n' for note in notes)
edit(glob.glob('data/*.metainfo.xml')[0], r'^  <releases>\n', f'''  <releases>
    <release version="{version}" date="{datetime.datetime.now(datetime.UTC):%Y-%m-%d}">
      <description>
        <ul>
{items}        </ul>
      </description>
    </release>
''')
print(version)
