"""Build a private host bundle from an allowlist. No network, signing, or upload."""
import hashlib
import json
from pathlib import Path
import io
import os
import re
import tarfile
import zipfile
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]


def run(*args, env=None):
    return subprocess.check_output(args, cwd=ROOT, env=env, text=True, encoding='utf8').strip()


def notices(metadata, host):
    used = set(run('cargo', 'tree', '--target', host, '--frozen', '-p', 'wxt-cli', '--edges', 'normal,build',
                   '--prefix', 'none', '-f', '{p}').splitlines())
    for dep in sorted(metadata['packages'], key=lambda p: p['id']):
        name = dep['name']+' v'+dep['version']
        if not dep['source'] or not any(line.split(' (')[0] == name for line in used):
            continue
        yield name + ' — ' + dep['license']
        folder = Path(dep['manifest_path']).parent
        files = sorted(file for file in folder.glob('LICENSE*')
                       if file.is_file() and 'APACHE' not in file.name.upper())
        if not files:
            raise ValueError('Review third-party notices for '+name)
        for file in files:
            yield file.read_text(encoding='utf-8')


def main():

    metadata = json.loads(run('cargo','metadata','--frozen','--format-version','1'))
    target = Path(metadata['target_directory'])
    host = next(line[6:] for line in run('rustc','-vV').splitlines() if line.startswith('host: '))
    windows = 'windows' in host
    # Explicitly build this host even if CARGO_BUILD_TARGET was set.
    # Use encoded flags because workspaces and home directories may have spaces.
    env = os.environ.copy()
    cargo = Path(env.get('CARGO_HOME', Path.home()/'.cargo')).absolute()
    roots = {ROOT, cargo, Path.home(), target}
    roots.update(p.resolve() for p in list(roots))
    roots.update(Path(dep['manifest_path']).parent.parent for dep in metadata['packages']
                 if dep['source'] and dep['source'].startswith('registry+'))
    flags = env.get('CARGO_ENCODED_RUSTFLAGS') or chr(31).join(env.get('RUSTFLAGS','').split())
    remap = [f'--remap-path-prefix={path}=/build/src'
             for path in sorted(roots, key=lambda item: (len(str(item)), str(item)))]
    env['CARGO_ENCODED_RUSTFLAGS'] = chr(31).join(([flags] if flags else []) + remap)
    run('cargo','build','--release','--frozen','-p','wxt-cli','--target',host,env=env)
    executable = target/host/'release'/('wenxingtu.exe' if windows else 'wenxingtu')
    version = run(str(executable),'--version').split()[1]
    if not re.fullmatch(r'[0-9]+\.[0-9]+\.[0-9]+(?:-[A-Za-z0-9.-]+)?', version):
        raise ValueError('Unexpected program version')
    name = f'wenxingtu-{version}-{host}'
    dist = target / 'dist'
    dist.mkdir(exist_ok=True)
    files = {file.name: file.read_bytes() for file in (
        executable, ROOT/'LICENSE', ROOT/'docs'/'START.md', ROOT/'docs'/'portability.md')}
    files['THIRD-PARTY.txt'] = '\n\n'.join(notices(metadata, host)).encode('utf8')
    for label, data in files.items():
        if any(token in data for path in roots if path.parent != path
               for token in {os.fsencode(str(path)),os.fsencode(path.as_posix())}) or re.search(
                rb'/Users/[^/]+/|/home/[^/]+/|[A-Za-z]:[\\/]Users[\\/][^\\/]+[\\/]', data):
            raise ValueError(f'{label}: local build path detected')
    archive = dist / (name + ('.zip' if windows else '.tar.gz'))
    # Never inherit the builder's uid/gid, user name, timestamps or extra
    # files from a staging folder. Check before replacing an existing archive.
    with tempfile.TemporaryDirectory(dir=dist) as tmp:
        candidate = Path(tmp)/archive.name
        if windows:
            with zipfile.ZipFile(candidate, "w") as z:
                for label, data in files.items():
                    z.writestr(zipfile.ZipInfo(name+'/'+label),data,zipfile.ZIP_DEFLATED)
            with zipfile.ZipFile(candidate) as z:
                decoded = {n:z.read(n) for n in z.namelist()}
        else:
            with tarfile.open(candidate, "w:gz", format=tarfile.USTAR_FORMAT) as t:
                for label,data in files.items():
                    item = tarfile.TarInfo(name+'/'+label)
                    item.mode = 0o755 if label == executable.name else 0o644
                    item.size = len(data)
                    t.addfile(item, io.BytesIO(data))
            with tarfile.open(candidate) as t:
                if any(not m.isfile() or m.uid or m.gid or m.uname or m.gname for m in t):
                    raise ValueError('Unexpected archive metadata')
                decoded = {m.name:t.extractfile(m).read() for m in t.getmembers()}
        if decoded != {name+'/'+k:v for k,v in files.items()}:
            raise ValueError('Unexpected archive contents')
        digest = hashlib.sha256(candidate.read_bytes()).hexdigest()
        checksum = Path(str(candidate)+'.sha256')
        checksum.write_text(f'{digest}  {archive.name}\n', encoding='ascii')
        candidate.replace(archive)
        checksum.replace(dist/checksum.name)
    print(archive.name,digest)


if __name__ == '__main__':
    main()
