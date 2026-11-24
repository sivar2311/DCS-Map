#!/usr/bin/env python3
"""check_i18n.py - check the language files of the interface (src/i18n/*.json).

Every language must have exactly the keys of en.json, and every key the code uses must exist:
t('key') / tn('key', n) in src/*.js, data-i18n* in src/index.html, and the keys built from lists
(`layer.${k}`, `kind.${k}`, `kindname.${k}`, `style.${s}`).

  python tools/check_i18n.py
"""
import glob, json, os, re, sys

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), '..'))
SRC = os.path.join(ROOT, 'src')
# keys built in code from these lists (main.js: OVERLAYS, LABELS, KINDS; styles of the backend)
BUILT = {
    'layer': ['water', 'towns', 'power', 'rail', 'roads', 'borders', 'mgrs', 'lines', 'afmap', 'airfields', 'placenames', 'navaids'],
    'kind': ['civil', 'military', 'airfield', 'road', 'grass', 'heli'],
    'kindname': ['civil', 'military', 'airfield', 'road', 'grass', 'heli'],
    'style': ['landuse', 'memap', 'topo', 'chart', 'satellite', 'vectorsat'],
}


def used_keys():
    keys = set()
    for f in glob.glob(os.path.join(SRC, '*.js')):
        s = open(f, encoding='utf-8').read()
        keys |= set(re.findall(r"\bt\('([\w.]+)'", s))
        keys |= {k + suf for k in re.findall(r"\btn\('([\w.]+)'", s) for suf in ('.one', '.other')}
        keys |= set(re.findall(r"'(err\.\w+)'", s))
    keys |= set(re.findall(r'data-i18n(?:-title|-placeholder)?="([\w.]+)"', open(os.path.join(SRC, 'index.html'), encoding='utf-8').read()))
    keys |= {f'{p}.{k}' for p, ks in BUILT.items() for k in ks}
    # error codes of the backend: Err("err.<code>…") in src-tauri
    for f in glob.glob(os.path.join(ROOT, 'src-tauri', 'src', '*.rs')):
        keys |= set(re.findall(r'"(err\.\w+)', open(f, encoding='utf-8').read()))
    return keys


def main():
    files = {os.path.basename(f)[:-5]: json.load(open(f, encoding='utf-8')) for f in sorted(glob.glob(os.path.join(SRC, 'i18n', '*.json')))}
    en = set(files['en'])
    bad = 0
    for lang, d in files.items():
        for k in sorted(en - set(d)):
            print(f'{lang}: missing {k}'); bad += 1
        for k in sorted(set(d) - en):
            print(f'{lang}: not in en.json {k}'); bad += 1
    used = used_keys()
    for k in sorted(used - en):
        print(f'used but missing: {k}'); bad += 1
    for k in sorted(en - used):
        print(f'unused: {k}'); bad += 1
    print(f'{len(files)} languages, {len(en)} keys, {bad} problems')
    sys.exit(1 if bad else 0)


if __name__ == '__main__':
    main()
