#!/usr/bin/env python3
"""measure.py - ISO 도면 엔진의 시간과 최대 메모리를 잰다. 처음 실행과 예열 뒤 실행을 나누어 적는다.

사용:
    cargo build --release --bin iso
    python tools/measure.py ../examples/PCF              # 부품이 많은 50개 라인과 고르게 뽑은 50개 라인

파일 이름은 적지 않는다. 표본이 실제 프로젝트 자료일 수 있다.
"""
import argparse
import os
import re
import subprocess
import sys
import tempfile
import time


def peak(process):
    """끝난 프로세스가 가장 많이 쓴 메모리(MB)"""
    if os.name != 'nt':
        return None
    import ctypes
    from ctypes import wintypes

    class Counters(ctypes.Structure):
        _fields_ = [('cb', wintypes.DWORD), ('faults', wintypes.DWORD)] + [
            (n, ctypes.c_size_t) for n in ('peak', 'now', 'a', 'b', 'c', 'd', 'e', 'f')]
    c = Counters()
    c.cb = ctypes.sizeof(c)
    ok = ctypes.windll.psapi.GetProcessMemoryInfo(wintypes.HANDLE(int(process._handle)), ctypes.byref(c), c.cb)
    return c.peak / 1048576. if ok else None


def draw(iso, pcf, out):
    t = time.perf_counter()
    p = subprocess.Popen([iso, pcf, os.path.join(out, 'x.svg'), os.path.join(out, 'x.json')],
                         stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    p.wait()
    return time.perf_counter() - t, peak(p), p.returncode


def rank(values, q):
    v = sorted(values)
    return v[min(len(v) - 1, int(round(q * (len(v) - 1))))]


def main():
    ap = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    ap.add_argument('folder')
    ap.add_argument('--iso', default='target/release/iso' + ('.exe' if os.name == 'nt' else ''))
    ap.add_argument('--runs', type=int, default=10)
    a = ap.parse_args()
    iso = os.path.abspath(a.iso)
    files = sorted(os.path.join(a.folder, f) for f in os.listdir(a.folder) if f.lower().endswith('.pcf'))
    if not files:
        sys.exit('PCF 가 없다')

    def parts(f):
        with open(f, encoding='latin-1') as h:
            return len(re.findall(r'(?m)^(?!WELD|SUPPORT|END-|UNITS|ISOGEN|PIPELINE|MATERIALS|MESSAGE)[A-Z][A-Z0-9-]+\s*$',
                                  h.read()))
    count = {f: parts(f) for f in files}
    sets = (('부품이 많은 50개', sorted(files, key=lambda f: -count[f])[:50]),
            ('고르게 뽑은 50개', files[::max(1, len(files) // 50)][:50]))
    with tempfile.TemporaryDirectory() as out:
        for name, chosen in sets:
            t = time.perf_counter()
            first = [draw(iso, f, out) for f in chosen]
            batch = time.perf_counter() - t
            slow = max(range(len(chosen)), key=lambda i: first[i][0])
            again = [draw(iso, chosen[slow], out)[0] for _ in range(a.runs)]
            sizes = [count[f] for f in chosen]
            memory = [m for _, m, _ in first if m]
            print('%s (부품 %d~%d개)' % (name, min(sizes), max(sizes)))
            print('  라인 하나: 중앙값 %.3f초, p95 %.3f초, 최대 %.3f초' % (
                rank([x[0] for x in first], .5), rank([x[0] for x in first], .95), max(x[0] for x in first)))
            print('  50개 차례로: %.2f초, 실패 %d개, 최대 메모리 %s' % (
                batch, sum(x[2] != 0 for x in first), '%.1f MB' % max(memory) if memory else '재지 못함'))
            print('  가장 느린 라인(부품 %d개): 처음 %.3f초, 다시 %d번 중앙값 %.3f초, p95 %.3f초' % (
                count[chosen[slow]], first[slow][0], a.runs, rank(again, .5), rank(again, .95)))


if __name__ == '__main__':
    main()
