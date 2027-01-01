"""Summarize a finished run without printing any questions, answers, or identifiers of real users."""
import argparse
from collections import Counter
import csv
import json
import math
from pathlib import Path
import re
import sqlite3
import statistics

HERE = Path(__file__).resolve().parent


def percentile(xs, p):
    return sorted(xs)[math.ceil(len(xs) * p) - 1] if xs else None


def report(path):
    data = {}
    for log in path.glob('[0-9].jsonl'):
        for line in log.read_text(encoding='utf-8').splitlines():
            row = json.loads(line)
            assert row['id'] not in data
            data[row['id']] = row['body']
    if not data:
        raise ValueError('No run data')
    counters = Counter()
    for db in path.glob('[0-9]/wenxingtu.sqlite3'):
        db = db.resolve()
        if Path(str(db)+'-wal').exists():
            raise ValueError('Wait for every worker to close')
        with sqlite3.connect(db.as_uri()+'?mode=ro&immutable=1',uri=True) as con:
            for state, count, inputs, outputs, price in con.execute(
                'SELECT state,count(*),sum(actual_in),sum(actual_out),sum(actual_cost) '
                'FROM model_attempts GROUP BY state'
            ):
                counters.update({state: count, 'in': inputs or 0, 'out': outputs or 0, 'micro_yuan': price or 0})
    bodies = '\n'.join(data.values())
    checks = re.findall(r'已确认 (\d+) 次 · 用量 (\d+) 入 / (\d+) 出',bodies)
    assert tuple(map(sum,zip(*(map(int,c) for c in checks)))) == (
        counters['settled'],counters['in'],counters['out']
    ), 'Terminal receipts differ from database'
    visible = [int(t) for t in re.findall('审核就绪 (\\d+) ms', bodies)]
    starts = [int(t) for t in re.findall('主讲首片 (\\d+) ms', bodies)]
    replies = {k:[r.split('主讲首片')[0].split('审核就绪')[0].strip()
                  for r in b.split('老师　')[1:]] for k,b in data.items()}
    lengths = [len(r) for rr in replies.values() for r in rr]
    assert len(lengths) == len(visible)
    print(path.name,dict(counters), 'turns',len(checks),'shown',len(visible),
          'first/ready p50',percentile(starts,.5),percentile(visible,.5),
          'ready p95',percentile(visible,.95),'median chars',statistics.median(lengths),
          'over 300',sum(n > 300 for n in lengths),
          'blocked',[k for k,b in data.items() if '未通过本地保护' in b])
    if 'D01' in data:
        for mode in ['solo','joint','consult','review']:
            group = [data[f'S{i}-{mode}'] for i in range(36,46)]
            cost = sum(round(float(x)*1_000_000) for b in group
                       for x in re.findall(r'(?:按高峰价|参考价)估算 ¥([0-9.]+)',b))
            print(mode, 'paid',sum(int(x) for b in group for x in re.findall('已确认 (\\d+) 次 · 用量',b)),
                  'cost',cost,'ready p50',percentile([int(x) for b in group
                      for x in re.findall('审核就绪 (\\d+) ms',b)],.5))
    if 'P01-4' in data and len(data)==64:
        with (HERE/'scenarios/probes.tsv').open(encoding='utf-8') as f:
            rules = {r['id']:r['groups'].split(';') for r in csv.DictReader(f,delimiter='\t')}
        misses, sentences = [], []
        for k,aa in sorted(replies.items()):
            answer = aa[0] if aa else ''
            if not all(re.search(pattern,answer,re.I) for pattern in rules[k[:3]]):
                misses.append(k)
            n = {'P07':1,'P11':2,'P14':1}.get(k[:3])
            if n and len(re.findall('[。？！]',answer)) != n:
                sentences.append(k)
        print('cue misses', misses, 'sentence count misses',sentences)
    return counters


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('runs',type=Path,nargs='+')
    print('total',dict(sum((report(root) for root in p.parse_args().runs),Counter())))
