"""Exercise actual 32 MiB post-merge limits on two small-enough individual packages."""
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
EXE = ROOT/'target'/'release'/('wenxingtu.exe' if os.name == 'nt' else 'wenxingtu')


def generate(folder, group):
    sample = (ROOT/'docs/portability.md').read_text(encoding='utf-8').split('```json')[1].split('```')[0]
    package = json.loads(sample)
    branch = 'branch-'+str(group)
    package['branches'] = [branch]
    package['records'] = [
        dict(turn_id=f't-{group}-{i}', branch=branch, branch_position=i,
             version=f'v-{group}-{i}', question='abc', answer='x'*62_000,
             displayed_bytes=62_000, prior_hint=False, quoted=False, created_at=1767225600,
             revision=1, lineage=[dict(revision=1,uid=f'{group*1000+i:032x}')],evidence=[])
        for i in range(1,281)
    ]
    path = folder/f'{group}.wxt.json'
    with path.open('x',encoding='utf8') as stream:
        json.dump(package,stream,ensure_ascii=False)
    print('file bytes',path.stat().st_size)
    assert (16 << 20) < path.stat().st_size < (32 << 20)
    return path.name


def main():
    os.umask(0o077)
    with tempfile.TemporaryDirectory() as tmp:
        folder = Path(tmp)
        one,two = [generate(folder,n) for n in (1,2)]
        result = subprocess.run(
            [str(EXE),'chat','--offline','--data-dir',str(folder/'private')],
            cwd=folder,encoding='utf-8',capture_output=True,check=True,timeout=150,
            input=f'/import {one}\n/import confirm\n/import {two}\n/import confirm\n/exit\n')
        assert result.stdout.count('已导入 · 新增 280') == 1 and '超过' in result.stdout, result.stdout[-480:]
        db = folder/'private'/'replay'/'wenxingtu.sqlite3'
        with sqlite3.connect(db.as_uri()+'?mode=ro&immutable=1',uri=True) as con:
            assert con.execute('SELECT count(*) FROM learning_sources').fetchone() == (280,)
            assert con.execute('PRAGMA integrity_check').fetchone() == ('ok',)
        con.close()
        print('Oversized merge rejected without partial changes.')


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Run without -O to keep all assertions active")
    main()
