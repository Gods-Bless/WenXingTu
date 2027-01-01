"""Offline public-tree preflight and version-bound independent review check."""
import argparse
import hashlib
import json
from pathlib import Path, PurePosixPath
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
TEXT = {".rs", ".toml", ".py", ".md", ".txt", ".json", ".html", ".css", ".js",
        ".tsv", ".yml", ".yaml", ".sql"}
SPECIAL = {"LICENSE", ".gitignore", ".gitattributes", "Cargo.lock"}
MOBILE_SOURCE = {'.dart','.swift','.xml','.kts','.kt','.xcconfig',
                 '.pbxproj','.xcscheme','.xcworkspacedata','.xcsettings','.storyboard'}
MOBILE_FILES = {'pubspec.lock','android/gradle.properties',
                'android/gradle/wrapper/gradle-wrapper.properties',
                'ios/Runner/Info.plist','ios/Flutter/AppFrameworkInfo.plist',
                'ios/Runner/Runner-Bridging-Header.h'}
MOBILE_ICON = re.compile(
    r'android/app/src/main/res/mipmap-(?:m|h|x{1,3}h)dpi/ic_launcher\.png'
    r'|ios/Runner/Assets\.xcassets/(?:AppIcon\.appiconset/Icon-App-[0-9.x]+@[123]x'
    r'|LaunchImage\.imageset/LaunchImage(?:@[23]x)?)\.png')
PRIVATE = re.compile(
    rb"-----BEGIN [A-Z ]*PRIVATE KEY-----|(?:gh[pousr]_|github_pat_)[a-zA-Z0-9_]{20,}"
    rb"|[a-zA-Z]:[\\/]Users[\\/][\w.-]+[\\/]|/(?:home|Users)/[\w.-]+/"
    rb"|Bearer\s+[a-zA-Z0-9._-]{20,}|(?:my|[\w-]+)\.feishu\.cn/(?:wiki|docx)/[\w-]+"
)
FAKES = {
    'crates/wxt-model/src/transport.rs': {b'sk-' b'onlyafakefortests'},
    'crates/wxt-local/src/credentials.rs': {b'sk-' b'0000000000000000', b'sk-' b'synthetic_import-only'},
    'crates/wxt-local/tests/credentials.rs': {b'sk-' b'synthetic_import-only'},
}


def require(ok, message):
    if not ok:
        raise ValueError(message)


def check_file(name, data):
    path = PurePosixPath(name)
    app = path.is_relative_to('apps/mobile')
    relative = path.relative_to('apps/mobile').as_posix() if app else ''
    if app:
        require(not set(path.parts) & {'.dart_tool','build','.gradle','jniLibs',
                'Pods','xcuserdata','ephemeral','DerivedData','Native','.cxx'},
                'generated mobile artifact')
        require(path.name not in {'Generated.xcconfig','GeneratedPluginRegistrant.h',
                'local.properties','key.properties'}, 'generated mobile settings')
    platform = app and (path.suffix in MOBILE_SOURCE or relative in MOBILE_FILES
                        or path.name in {'.gitignore','IDEWorkspaceChecks.plist'})
    image = path.suffix == '.png' and path.parent == PurePosixPath('docs/images')
    image = image or bool(MOBILE_ICON.fullmatch(relative))
    require(name in SPECIAL or path.suffix in TEXT or image or platform, 'unexpected public file type')
    require(not name.lower().endswith(('.wxt.json', '.key.json', '.env.json'))
            and not set(path.parts) & {'target', 'data', 'secrets', '.wenxingtu'},
            'private data or build output')
    require(not PRIVATE.search(data), 'possible credential, private link or local path')
    candidates = set(re.findall(rb'(?<![a-zA-Z0-9])sk-[a-zA-Z0-9_-]{16,}', data))
    require(candidates <= FAKES.get(name, set()), 'possible model key')
    if image:
        require(data.startswith(b'\x89PNG\r\n\x1a\n'), 'unexpected image format')
        return
    require(b'\x00' not in data, 'unexpected binary content')
    body = data.decode('utf-8')
    if path.suffix == '.json':
        doc = json.loads(body)
        if isinstance(doc, dict) and doc.get('format') == 'wenxingtu.student':
            require(name == 'crates/wxt-local/tests/fixtures/catalog_v1_replay.json'
                    and doc.get('replay') is True, 'unexpected student archive')
    if path.suffix == '.md':
        for link in re.findall(r'\]\(([^)]*)\)', body):
            target = link.split('#')[0]
            if not target or '://' in target:
                continue
            dest = (ROOT / path.parent / target).resolve()
            require(ROOT in dest.parents and dest.exists(), 'missing or external document target')


def fingerprint(record):
    names = subprocess.check_output(
        ['git','ls-files','--cached','--others','--exclude-standard','-z'], cwd=ROOT
    ).decode('utf-8').split('\0')
    names = sorted(filter(None, names))
    require(len(names) == len(set(names)), 'unmerged entries')
    required = {'README.md','LICENSE','Cargo.toml','Cargo.lock','evals/independent.py',
                '.github/workflows/ci.yml','docs/RELEASE.md','SECURITY.md','tools/release.py'}
    require(required.issubset(names), 'missing release prerequisites')
    digest = hashlib.sha256()
    for name in names:
        path = ROOT / name
        try:
            require(path.is_file() and path.resolve() == path, 'missing file or link')
            require(path.stat().st_size < 5 * 1024 * 1024, 'unexpected file size')
            data = path.read_bytes()
            check_file(name, data)
        except (ValueError, OSError) as exc:
            raise ValueError(f'{name!r} failed preflight ({exc})') from None
        if name != record:
            # Fixed-width content hash and unambiguous path delimiter.
            digest.update(name.encode('utf8') + b'\0' + hashlib.sha256(data).digest())
    print(f'Public tree checked: {len(names)} files')
    return digest.hexdigest()


def check_review(review, version, digest):
    require(review.get('version') == version and review.get('tree_sha256') == digest,
            'independent review missing or stale for this candidate')
    require(review.get('reviewer') in ('independent-agent','independent-human')
            and review.get('scope') == 'developer-preview', 'missing reviewer or release scope')
    require(review.get('decision') == 'pass' and review.get('blockers') == [],
            'unresolved release blockers')
    for field in ['fixed_cases','fresh_cases']:
        count = review.get(field)
        require(type(count) is int and count > 0 and review.get(field+'_passed') == count,
                'incomplete independent checks: '+field)
    for field in ['method','findings','retest','limitations']:
        require(isinstance(review.get(field), str) and review[field].strip(), 'missing '+field)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--require-review', action='store_true')
    parser.add_argument('--cli', type=Path, default=ROOT/'target'/'release'/(
        'wenxingtu.exe' if sys.platform == 'win32' else 'wenxingtu'))
    parser.add_argument('--tag')
    args = parser.parse_args()
    version = re.search(r'^version = "([0-9]+\.[0-9]+\.[0-9]+)"$',
                        (ROOT/'Cargo.toml').read_text(encoding='utf8'), re.M).group(1)
    record = f'docs/reviews/{version}.json'
    digest = fingerprint(record)
    print(f'Candidate {version} tree_sha256 {digest}', flush=True)
    if args.tag is not None:
        require(args.tag == 'v'+version, 'tag does not match Cargo.toml')
    if not (args.require_review or args.tag):
        return
    review = json.loads((ROOT/record).read_text(encoding='utf8'))
    check_review(review, version, digest)
    cli = args.cli.resolve(strict=True)
    actual = subprocess.check_output([str(cli),'--version'],text=True,timeout=10).strip()
    require(actual == 'wenxingtu '+version, 'wrong binary version')
    result = subprocess.check_output(
        [sys.executable, '-I', str(ROOT/'evals/independent.py'), '--cli', str(cli)],
        cwd=ROOT, text=True, timeout=300,
    ).strip()
    count = review['fixed_cases']
    require(result == f'Independent offline scenarios passed: {count}/{count}',
            'fixed case count differs from recorded assessment')
    print(result)
    print('Independent review record and offline replay passed.')


if __name__ == '__main__':
    try:
        main()
    except (ValueError, OSError, subprocess.CalledProcessError, subprocess.TimeoutExpired) as error:
        sys.exit(f'Release check stopped: {error}')
