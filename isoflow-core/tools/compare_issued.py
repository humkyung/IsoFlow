#!/usr/bin/env python3
"""compare_issued.py - 발행된 ISOGEN 도면(.i01)과 같은 입력(.idf)을 우리 엔진으로 그린 도면을 숫자로 비교한다.

왜 필요한가: 표본 PCF 는 '그려지는가' 만 알려 준다. 치수를 어디서 나누는지, 절단 길이와 수량이 맞는지는 실제로 발행된
도면과 비교해야 안다. 눈으로만 보면 빠진 치수 하나를 놓친다.

사용:
    cargo build --release --bin iso
    python tools/compare_issued.py ../examples/IDF                 # 결과는 target/issued/ 에 쓴다

입력은 같은 폴더에 있는 <이름>.idf 와 <이름>.i01 한 쌍이다. 실제 프로젝트 자료이므로 결과까지 저장소에 넣지 않는다
(target/ 과 /examples/ 는 .gitignore 에 있다). 비교하지 않는 것: 무게, 건물 기둥까지의 치수 - PCF 에 없다.

IDF 기록의 뜻은 backend 의 IdfRecordMap.java 를 따른다.
"""
import argparse
import collections
import html
import json
import math
import os
import re
import struct
import subprocess
import sys
import time

INCH = {6: .125, 8: .25, 10: .375, 15: .5, 20: .75, 25: 1, 32: 1.25, 40: 1.5, 50: 2, 65: 2.5, 80: 3, 90: 3.5, 100: 4,
        125: 5, 150: 6, 200: 8, 250: 10, 300: 12, 350: 14, 400: 16, 450: 18, 500: 20, 550: 22, 600: 24, 650: 26,
        **{dn: dn // 25 for dn in range(700, 3600, 50)}}
DN = {v: k for k, v in INCH.items()}
# 이보다 짧은 숫자는 치수가 아니라 품목 번호로 본다
SMALLEST = 20
# 플랜지 면 사이의 틈 - IDF 에는 개스킷이 기록으로 오지 않는다
GASKET = 7.0


# ── IDF → PCF ────────────────────────────────────────────────────────────────

class Leg:
    def __init__(self, code, a, b, bore, item, flag, skey):
        self.code, self.a, self.b, self.bore, self.item, self.flag, self.skey = code, a, b, bore, item, flag, skey
        self.other = None
        self.notes = {}


def read_idf(path):
    legs, items, names, head, origin = [], [], [], {}, (0., 0., 0.)
    started, last = False, None
    for line in open(path, encoding='latin-1'):
        line = line.rstrip('\r\n')
        m = re.match(r'\s*(-?\d+)(?=\s|$)', line[:6])
        if not m:
            continue
        code = int(m.group(1))
        if code < 0:
            text = line[6:19].ljust(13)
            if code == -1:
                if last is not None:
                    last[0][last[1]] += text
                continue
            if code in (-20, -21):
                box = items if code == -20 else names
                box.append(text)
                last = (box, len(box) - 1)
            else:
                box = legs[-1].notes if legs else head
                if code in (-6, -11, -41):
                    box = head
                box.setdefault(code, text)
                last = (box, code)
            continue
        if ',' not in line or len(line) < 80:
            continue
        nums, _, rest = line[4:].partition(',')
        n = nums.split()
        f = [x.strip() for x in rest.split(',')]
        if len(n) < 8:
            continue
        started, last = True, None
        if code == 300:
            origin = tuple(float(v) * 1000 for v in n[:3])
            continue
        p = [float(v) / 100 for v in n[:6]]
        if code == 0 and not any(p) and legs and legs[-1].code == 55:
            # 리듀서의 다른 쪽 구경은 좌표 없이 다음 줄에 온다
            legs[-1].other = int(n[6])
            continue
        legs.append(Leg(code, tuple(p[:3]), tuple(p[3:]), int(n[6]), int(n[7]), f[1], f[2]))
    if not started:
        raise ValueError('부품 기록이 없다')
    strip = lambda t: re.sub(r'\s+', ' ', t).strip()
    return legs, [strip(t) for t in items], [strip(t) for t in names], {k: strip(v) for k, v in head.items()}, origin


HEAD = {36: 35, 31: 30, 46: 45, 47: 45, 51: 50, 52: 50, 53: 50, 41: 40, 42: 40, 71: 70, 72: 70, 81: 80, 82: 80, 93: 90,
        96: 95, 137: 136}
KIND = {100: 'PIPE', 105: 'FLANGE', 107: 'FLANGE-BLIND', 110: 'GASKET', 120: 'WELD', 125: 'CAP', 130: 'VALVE',
        132: 'TRAP', 55: 'REDUCER-CONCENTRIC', 35: 'ELBOW', 30: 'BEND', 45: 'TEE', 50: 'CROSS', 40: 'OLET', 70: 'TEE',
        80: 'VALVE-3WAY', 90: 'INSTRUMENT', 95: 'MISC-COMPONENT', 136: 'FILTER'}


# 서포트 기록 - 배관은 여기서 끊어 적지만 실제로 자르지는 않는다
SUPPORT = 150


def far(a, b):
    return math.dist(a, b) if hasattr(math, 'dist') else math.sqrt(sum((x - y) ** 2 for x, y in zip(a, b)))


def snap(legs):
    """같은 자리인데 0.01 mm 어긋난 좌표를 하나로 모은다 - 우리 엔진은 맞닿은 끝을 좌표로 찾는다"""
    seen = []

    def one(p):
        for q in seen:
            if far(p, q) < .5:
                return q
        seen.append(p)
        return p
    for l in legs:
        l.a, l.b = one(l.a), one(l.b)


def build(legs, problems):
    """조각을 부품으로 묶는다. 돌려주는 것: (kind, skey, 끝점들, 중심, 분기, 머리 조각) 목록"""
    groups = []
    for l in legs:
        if l.code in (149, 151, 153, 301, 999) or (l.code == 0 and not any(l.a + l.b)):
            continue
        if l.code == 0 or l.code in HEAD:
            want = HEAD.get(l.code)
            for g in reversed(groups):
                same = g[0].skey == l.skey if want is None else g[0].code == want
                if same and any(far(p, q) < .5 for x in g for p in (x.a, x.b) for q in (l.a, l.b)):
                    g.append(l)
                    break
            else:
                problems.append('짝 없는 조각 %d' % l.code)
        elif l.code in KIND or l.code == SUPPORT:
            groups.append([l])
        else:
            problems.append('모르는 기록 %d' % l.code)
    parts = []
    for g in groups:
        h = g[0]
        if h.code == SUPPORT:
            parts.append(('SUPPORT', '', [], h.a, None, h, g))
            continue
        kind, skey = KIND[h.code], next((x.skey for x in g if x.skey), '')
        if kind == 'WELD':
            parts.append((kind, skey, [(h.a, h.bore), (h.a, h.bore)], None, None, h, g))
            continue
        if kind == 'OLET':
            stub = max(g, key=lambda x: far(x.a, x.b))
            parts.append((kind, skey, [], h.a, (stub.b, stub.bore), stub, g))
            continue
        # 길이 0 인 티 다리도 끝점이다 - 버리면 티가 두 갈래가 된다
        real = [x for x in g if far(x.a, x.b) > .5 or (kind == 'TEE' and x.code in (46, 47))]
        side = [x for x in real if x.code == 0]
        real = [x for x in real if x.code != 0]
        if not real:
            problems.append('길이 없는 %s' % kind)
            continue
        if kind == 'TEE' and len(real) == 2:
            # 분기가 없는 티 기록도 있다 - 중심에서 끝난 것으로 본다
            hub = next((p for p in (real[0].a, real[0].b) if any(far(p, q) < .5 for q in (real[1].a, real[1].b))), None)
            if hub:
                stub = Leg(47, hub, hub, real[0].bore, 0, real[0].flag, '')
                real.append(stub)
        if len(real) == 1:
            x = real[0]
            parts.append((kind, skey, [(x.a, x.bore), (x.b, x.bore)], None, None, h, g))
            continue
        hub = next(p for p in (real[0].a, real[0].b) if any(far(p, q) < .5 for q in (real[1].a, real[1].b)))
        tips = [((x.b if far(x.a, hub) < .5 else x.a), x.bore) for x in real]
        way = [tuple((t[0][k] - hub[k]) / (far(t[0], hub) or 1) for k in range(3)) for t in tips]
        cos = lambda i, j: sum(a * b for a, b in zip(way[i], way[j]))
        if len(tips) == 2:
            straight = cos(0, 1) < -.99
            parts.append((kind, skey, tips, None if straight else hub, None, h, g))
        else:
            i, j = min(((i, j) for i in range(len(tips)) for j in range(i)), key=lambda q: cos(*q))
            rest = [k for k in range(len(tips)) if k not in (i, j)]
            parts.append((kind, skey, [tips[i], tips[j]], hub, tips[rest[0]], h, g))
        if side:
            problems.append('바스켓 방향은 PCF 로 옮기지 않는다')
    return parts


def through(parts):
    """올렛과 서포트에서 끊어 적은 배관을 한 토막으로 합친다 - 실제로 자르지 않으며, PCF 에서는 관의 중간에 앉는다"""
    # 용접 기록 없이 맞닿은 배관도 한 토막이다 - 보온이나 스펙이 바뀌는 자리에서 끊어 적는다
    welds = [p[2][0][0] for p in parts if p[0] == 'WELD']
    seams = [e[0] for p in parts if p[0] == 'PIPE' for e in p[2] if not any(far(e[0], w) < .5 for w in welds)]
    for q in [p[3] for p in parts if p[0] in ('OLET', 'SUPPORT')] + seams:
        touch = [p for p in parts if p[0] == 'PIPE' and any(far(e[0], q) < .5 for e in p[2])]
        if len(touch) != 2 or touch[0][5].flag != touch[1][5].flag:
            continue
        ends = [e for p in touch for e in p[2] if far(e[0], q) >= .5]
        if len(ends) == 2 and abs(far(ends[0][0], ends[1][0]) - sum(far(e[0], q) for e in ends)) < .5:
            k = parts.index(touch[0])
            parts[k] = ('PIPE', touch[0][1], ends, None, None, touch[0][5], touch[0][6] + touch[1][6])
            parts.remove(touch[1])
    return parts


def to_pcf(path):
    legs, items, names, head, origin = read_idf(path)
    problems = []
    snap(legs)
    parts = through(build(legs, problems))
    tips = lambda p: p[2] + ([p[4]] if p[4] else [])
    fixed = []
    for p in parts:
        h = p[5]
        if p[0].startswith('REDUCER'):
            # 두 구경 가운데 어느 것이 어느 끝인지는 거기에 붙은 부품이 말한다. 한쪽이라도 알면 나머지가 정해진다
            sizes = [h.bore, h.other or h.bore]
            for k, (q, _) in enumerate(p[2]):
                near = [e[1] for o in parts if o is not p and not o[0].startswith('REDUCER')
                        for e in tips(o) if far(e[0], q) < .5]
                if any(b in sizes for b in near):
                    known = next(b for b in near if b in sizes)
                    rest = sizes[1 - sizes.index(known)]
                    sizes = [known, rest] if k == 0 else [rest, known]
                    break
            kind = 'REDUCER-ECCENTRIC' if p[1].startswith('RE') else 'REDUCER-CONCENTRIC'
            p = (kind, p[1], [(q, b) for (q, _), b in zip(p[2], sizes)]) + p[3:]
        elif p[0] == 'INSTRUMENT' and p[1].startswith('ID'):
            # 관 끝에 붙는 계기는 붙는 자리 하나만 적는다
            joined = [e for e in p[2] if any(o is not p and far(e[0], q[0]) <= GASKET for o in parts for q in tips(o))]
            p = ('INSTRUMENT-DIAL', p[1], (joined or p[2])[:1]) + p[3:]
        elif p[0] == 'INSTRUMENT' and p[3]:
            p = ('INSTRUMENT-3WAY' if p[4] else 'INSTRUMENT-ANGLE',) + p[1:]
        fixed.append(p)
    parts = fixed
    # 플랜지 면 사이의 틈을 개스킷으로 채운다. 발행 재료표에 없으므로 우리 표에서도 뺀다
    ends = [(e, i) for i, p in enumerate(parts) if p[0] != 'WELD' for e in p[2]]
    free = [(e, i) for e, i in ends if not any(j != i and far(e[0], o[0]) < .5 for o, j in ends)]
    gaps = []
    for x, (e, i) in enumerate(free):
        for o, j in free[x + 1:]:
            if i != j and .5 <= far(e[0], o[0]) <= GASKET and e[1] == o[1]:
                gaps.append(('GASKET', '', [e, o], None, None, None, []))
    out = ['ISOGEN-FILES ISOGEN.FLS', 'UNITS-BORE INCH', 'UNITS-CO-ORDS MM', 'UNITS-WEIGHT KGS', 'UNITS-BOLT-DIA INCH',
           'UNITS-BOLT-LENGTH MM', 'PIPELINE-REFERENCE %s' % (head.get(-41) or head.get(-6) or 'LINE'),
           '    PIPING-SPEC %s' % head.get(-11, '-')]

    def at(word, p, bore):
        size = '' if bore is None else ' %.4f' % INCH.get(bore, bore / 25.4)
        out.append('    %s %.4f %.4f %.4f%s' % ((word,) + tuple(v + o for v, o in zip(p, origin)) + (size,)))
    # 다른 도면으로 이어지는 끝 - 이름은 그 끝에 있는 부품의 주기에 있다. 옆 라인의 부품이면 우리 배관과 만나는 자리다
    tips = lambda p: [] if p[0] == 'WELD' else p[2] + ([p[4]] if p[4] else [])
    dotted = lambda p: p[5] is not None and p[5].flag == '1110000'
    own = [e for p in parts if not dotted(p) for e in tips(p)]
    said = []
    for p in parts:
        name = next((x.notes[-30].strip() for x in p[6] if x.notes.get(-30, '').strip()), None)
        if not name:
            continue
        met = [e for e in tips(p) if any(far(e[0], o[0]) < .5 for o in own)] if dotted(p) else []
        free = [e for e in tips(p) if sum(far(e[0], q[0]) < .5 for o in parts for q in tips(o)) == 1]
        for q, bore in met or free:
            if not any(far(q, o) < .5 for o in said):
                said.append(q)
                out.append('END-CONNECTION-PIPELINE')
                at('CO-ORDS', q, bore)
                out.append('    PIPELINE-REFERENCE %s' % name)
    for kind, skey, tips, centre, branch, h, g in parts + gaps:
        out.append(kind)
        if kind == 'SUPPORT':
            at('CO-ORDS', centre, h.bore)
            out.append('    NAME %s' % (h.notes.get(-22, '').strip() or 'SUPPORT'))
            continue
        for q, bore in tips:
            at('END-POINT', q, bore)
        if centre:
            at('CENTRE-POINT', centre, None if kind != 'OLET' else h.bore and g[0].bore)
        if branch:
            at('BRANCH1-POINT', *branch)
        if skey:
            out.append('    SKEY %s' % skey)
        if h is None:
            # 틈은 IDF 에 부품으로 오지 않았고, 발행 도면도 치수에 넣지 않는다
            out += ['    MATERIAL-LIST EXCLUDE', '    STATUS UNDIMENSIONED']
            continue
        turn = next((x.notes[-40].strip() for x in g if x.notes.get(-40, '').strip()), None)
        if turn and kind.startswith(('VALVE', 'INSTRUMENT')):
            out.append('    SPINDLE-DIRECTION %s' % turn)
        tag = h.notes.get(-22, '').strip()
        if tag and kind.startswith('INSTRUMENT'):
            out.append('    TAG %s' % tag)
        k = next((x.item for x in g if x.skey and x.item), h.item)
        if 0 < k <= len(items):
            out.append('    ITEM-CODE %s' % items[k - 1])
            if k <= len(names):
                out.append('    ITEM-DESCRIPTION %s' % names[k - 1])
        if h.flag == '1110000':
            out += ['    MATERIAL-LIST EXCLUDE', '    STATUS DOTTED-UNDIMENSIONED']
    return '\r\n'.join(out) + '\r\n', problems, len(parts)


# ── 도면의 글자 ───────────────────────────────────────────────────────────────

def dgn_texts(path):
    """MicroStation V7 2D 파일의 글자 요소: (x, y, 높이, 각도, 글)"""
    b = open(path, 'rb').read()

    def i32(e, o):
        hi, lo = struct.unpack_from('<HH', e, o)
        v = (hi << 16) | lo
        return v - (1 << 32) if v & 0x80000000 else v
    o, out = 0, []
    while o + 4 <= len(b) and not (b[o] == 0xff and b[o + 1] == 0xff):
        kind, deleted = b[o + 1] & 0x7f, b[o + 1] & 0x80
        e = b[o:o + struct.unpack_from('<H', b, o + 2)[0] * 2 + 4]
        o += len(e)
        if deleted or kind != 17 or len(e) < 60:
            continue
        t = e[60:60 + e[58]].decode('latin-1').rstrip()
        if t.strip():
            out.append((i32(e, 50), i32(e, 54), i32(e, 42) * 6 // 1000, round(i32(e, 46) / 360000.), t))
    return out


def theirs(path):
    r = dict(cuts=[], bill=collections.Counter(), dims=collections.Counter(), levels=set(), slopes=set(), rows={})
    loose = []
    row = None
    # 표는 한 줄이 글자 하나다. 위에서 아래로 읽는다
    texts = [t for _, _, _, _, t in sorted(dgn_texts(path), key=lambda t: (-t[1], t[0]))]
    if not any('QTY' in t for t in texts) and os.path.exists(path[:-4] + '.prt'):
        texts += [t.rstrip() for t in open(path[:-4] + '.prt', encoding='latin-1')]
    for t in texts:
        for n, size, dn in re.findall(r'<(\d+)>\s+(\d+)\s+(\d+)', t):
            r['cuts'].append((int(size), int(dn)))
        m = re.match(r'\s*(\d+)  (\S.*?)\s{2,}(\d+(?:X\d+)?)\s+([\d.]+)( M)?\s+(?:[\d.]+|-)$', t)
        if m:
            row = [m.group(2), m.group(3), float(m.group(4)), bool(m.group(5))]
            r['rows'][int(m.group(1))] = row
        elif row and re.match(r'\s{7}\S', t) and '<' not in t and len(t) < 60:
            row[0] += ' ' + t.strip()
        elif t.strip().isdigit():
            loose.append(int(t))
        elif re.match(r'\s*\d+ MM$', t):
            # 앵글 밸브의 다리 길이는 치수선 없이 화살표 글로 적는다
            r['dims'][int(t.split()[0])] += 1
        m = re.match(r'EL ([+-]?\d+)$', t.strip())
        if m:
            r['levels'].add(int(m.group(1)))
        r['slopes'] |= {int(v) for v in re.findall(r'SLOPE 1:(\d+)', t)}
    r['dims'].update(v for v in loose if v >= SMALLEST and v not in r['rows'])
    for name, size, qty, metres in r['rows'].values():
        a, _, b = size.partition('X')
        r['bill'][(key(name), a if a == b else size)] += qty
    return r


def key(name):
    return re.sub(r'[^A-Z0-9]', '', name.upper())[:16]


def ours(files):
    r = dict(cuts=[], bill=collections.Counter(), dims=collections.Counter(), levels=set(), slopes=set(), marks=[])
    for f in files:
        s = open(f, encoding='utf-8').read()
        table = collections.defaultdict(list)
        for x, y, em, t in re.findall(r"<text x='([-\d.]+)' y='([-\d.]+)' font-size='([\d.]+)'[^>]*>([^<]*)", s):
            x, y, t = float(x), float(y), html.unescape(t)
            if x >= 309:
                table[round(y, 1)].append((x, t))
            elif t.isdigit() and int(t) >= SMALLEST:
                r['dims'][int(t)] += 1
            m = re.match(r'EL ([+-]?\d+)$', t)
            if m:
                r['levels'].add(int(m.group(1)))
            r['slopes'] |= {int(v) for v in re.findall(r'SLOPE 1:(\d+)', t)}
        for y in sorted(table):
            cells = [t for _, t in sorted(table[y])]
            text = ' '.join(cells)
            marks = re.findall(r'<(\d+)> ([\d.]+) (\S+)', text)
            for n, size, bore in marks:
                r['cuts'].append((round(float(size)), dn_of(bore)))
                r['marks'].append(int(n))
            m = re.match(r'([FGB]?\d+) (.*?) (\S+(?: x \S+)?) ([\d.]+)( m)?$', text)
            if m and y < 160 and not marks:
                size = 'X'.join(str(dn_of(v)) for v in m.group(3).split(' x '))
                r['bill'][(key(m.group(2)), size)] += float(m.group(4))
    return r


def dn_of(bore):
    """1.1/2 · 1/2 · 16 처럼 적은 구경을 DN 으로"""
    v = 0.
    for part in bore.strip('"').replace('.1/', ' 1/').replace('.3/', ' 3/').replace('-', ' ').split():
        a, _, b = part.partition('/')
        try:
            v += float(a) / float(b) if b else float(a)
        except ValueError:
            return bore
    return DN.get(v, bore)


def pair(a, b, tolerance):
    """두 숫자 묶음에서 허용 오차 안의 짝을 하나씩 지운다. 돌려주는 것: 짝 수, a 에만, b 에만, 가장 큰 차이"""
    a, b, hit, worst, left = sorted(a), sorted(b), 0, 0, []
    for v in a:
        near = [w for w in b if (w[1:] if isinstance(w, tuple) else 0) == (v[1:] if isinstance(v, tuple) else 0)]
        first = lambda q: q[0] if isinstance(q, tuple) else q
        near = [w for w in near if abs(first(w) - first(v)) <= tolerance]
        if near:
            w = min(near, key=lambda q: abs(first(q) - first(v)))
            b.remove(w)
            hit, worst = hit + 1, max(worst, abs(first(w) - first(v)))
        else:
            left.append(v)
    return hit, left, b, worst


def main():
    ap = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    ap.add_argument('folder')
    ap.add_argument('--iso', default='target/release/iso' + ('.exe' if os.name == 'nt' else ''))
    ap.add_argument('--out', default='target/issued')
    ap.add_argument('--only', default='')
    a = ap.parse_args()
    if not os.path.isdir(a.out):
        os.makedirs(a.out)
    total = collections.Counter()
    worst = 0
    pairs = [os.path.join(d, f) for d, _, fs in os.walk(a.folder) for f in fs if f.lower().endswith('.i01')]
    for i, sheet in enumerate(sorted(pairs)):
        idf = sheet[:-4] + '.idf'
        if a.only not in sheet or not os.path.exists(idf):
            total['짝 없는 도면'] += not os.path.exists(idf)
            continue
        stem = os.path.join(a.out, '%02d' % i)
        text, problems, count = to_pcf(idf)
        open(stem + '.pcf', 'w', encoding='utf-8', newline='').write(text)
        t0 = time.time()
        run = subprocess.run([os.path.abspath(a.iso), stem + '.pcf', stem + '.svg', stem + '.json'], stdout=subprocess.PIPE,
                             stderr=subprocess.PIPE)
        spent = time.time() - t0
        name = os.path.relpath(sheet, a.folder)
        if run.returncode:
            total['실패'] += 1
            print('%02d %-34s 실패: %s' % (i, name, run.stderr.decode('utf-8', 'replace').strip()[:160]))
            continue
        report = json.load(open(stem + '.json', encoding='utf-8'))
        want = theirs(sheet)
        got = ours([os.path.join(a.out, s['file']) for s in report['sheets']])
        cut = pair(want['cuts'], got['cuts'], 1)
        dim = pair(want['dims'].elements(), got['dims'].elements(), 1)
        worst = max(worst, cut[3], dim[3])
        bill = {k: (want['bill'][k], got['bill'][k]) for k in set(want['bill']) | set(got['bill'])
                if abs(want['bill'][k] - got['bill'][k]) > (.11 if k[0].startswith('PIPE') else 0)}
        level = want['levels'] - got['levels']
        level = {v for v in level if not any(abs(v - w) <= 1 for w in got['levels'])}
        slope = {v for v in want['slopes'] if not any(abs(v - w) <= 1 for w in got['slopes'])}
        total.update({'도면': 1, '부품': count, '우리 장 수': len(report['sheets']),
                      '절단 일치': cut[0], '절단 발행만': len(cut[1]), '절단 우리만': len(cut[2]),
                      '치수 일치': dim[0], '치수 발행만': len(dim[1]), '치수 우리만': len(dim[2]),
                      '재료 줄': len(want['bill']), '재료 다름': len(bill), '표고': len(want['levels']), '표고 빠짐': len(level),
                      '기울기': len(want['slopes']), '기울기 다름': len(slope),
                      '점검 사항': len(report['warnings']), '겹침': sum(s['conflicts'] for s in report['sheets'])})
        print('%02d %-34s 부품 %3d 장 %d 절단 %d/%d 치수 %d/%d 재료 다름 %d %.2fs' % (
            i, name, count, len(report['sheets']), cut[0], len(want['cuts']), dim[0], sum(want['dims'].values()),
            len(bill), spent))
        for label, value in (('절단 발행만', cut[1]), ('절단 우리만', cut[2]), ('치수 발행만', dim[1]),
                             ('치수 우리만', dim[2]), ('재료 다름', bill), ('표고 빠짐', sorted(level)), ('기울기 다름', sorted(slope)),
                             ('점검', [w['code'] + ' ' + w['message'] for w in report['warnings']]),
                             ('변환', sorted(set(problems)))):
            if value:
                print('     %s: %s' % (label, value))
    print('\n합계 (허용 오차 1 mm, 가장 큰 차이 %d mm)' % worst)
    for k, v in total.items():
        print('  %-10s %s' % (k, v))


if __name__ == '__main__':
    sys.exit(main())
