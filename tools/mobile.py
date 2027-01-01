"""Build or test WenXingTu without a local server or an embedded credential."""
import argparse
import getpass
import os
from pathlib import Path
import platform
import plistlib
import re
import shutil
import subprocess
import sys
import tempfile
from zipfile import ZipFile

ROOT = Path(__file__).resolve().parents[1]
APP = ROOT / "apps" / "mobile"
NDK = "28.2.13676358"
ANDROID = {"arm64-v8a": "aarch64-linux-android", "x86_64": "x86_64-linux-android"}


def flutter(*arguments, env=None, cwd=APP):
    command = shutil.which("flutter")
    if not command:
        command = str(Path.home() / "Developer/flutter/bin/flutter")
        if not Path(command).is_file():
            raise SystemExit("Install Flutter and put its bin directory on PATH.")
    subprocess.run([command, *arguments], cwd=cwd, env=env, check=True)


def cargo(target, env, release=True):
    command = ["cargo", "build", "--frozen", "-p", "wxt-mobile"]
    if release:
        command.append("--release")
    env["CARGO_TARGET_DIR"] = str(ROOT / "target")
    if target:
        command.extend(["--target", target])
        roots = {ROOT, Path.home(), Path(env.get("CARGO_HOME", Path.home() / ".cargo"))}
        roots.update(p.resolve() for p in list(roots))
        flags = env.get("CARGO_ENCODED_RUSTFLAGS") or chr(31).join(env.get("RUSTFLAGS", "").split())
        args = flags.split(chr(31)) if flags else []
        if target.endswith("-android"):
            args.append("-Clink-arg=-Wl,-z,max-page-size=16384")
        for path in sorted(roots, key=lambda p: (len(str(p)), str(p))):
            args.append(f"--remap-path-prefix={path}=/build/src")
        env["CARGO_ENCODED_RUSTFLAGS"] = chr(31).join(args)
    subprocess.run(command, cwd=ROOT, env=env, check=True)
    return ROOT / "target" / target / ("release" if release else "debug")


def android():
    sdk = Path(os.getenv("ANDROID_HOME") or os.getenv("ANDROID_SDK_ROOT")
               or Path.home() / "Library/Android/sdk")
    ndk = Path(os.getenv("ANDROID_NDK_HOME") or sdk / "ndk" / NDK)
    system = {"darwin": "darwin-x86_64", "linux": "linux-x86_64", "win32": "windows-x86_64"}
    tools = ndk / "toolchains/llvm/prebuilt" / system[sys.platform] / "bin"
    if not tools.is_dir():
        raise SystemExit("Set ANDROID_HOME and install NDK " + NDK)
    for abi, target in ANDROID.items():
        env = os.environ.copy()
        cc = str(tools / (target + "24-clang" + (".cmd" if os.name == "nt" else "")))
        normalized = target.replace("-", "_")
        env["CC_" + normalized] = cc
        env["AR_" + normalized] = str(tools / ("llvm-ar.exe" if os.name == "nt" else "llvm-ar"))
        env["CARGO_TARGET_" + normalized.upper() + "_LINKER"] = cc
        lib = cargo(target, env) / "libwxt_mobile.so"
        data = lib.read_bytes()
        if any(bytes(p) in data for p in (Path.home(), ROOT)):
            raise SystemExit("Android library contains a local build path")
        out = APP / "android/app/src/main/jniLibs" / abi
        out.mkdir(exist_ok=True, parents=True)
        shutil.copy2(lib, out / lib.name)
        print("Ready", abi, flush=True)


def verify_apk():
    apk = APP / "build/app/outputs/flutter-apk/app-release.apk"
    with ZipFile(apk) as archive:
        abis = {path.split("/")[1] for path in archive.namelist() if path.startswith("lib/")}
        if abis != ANDROID.keys():
            raise SystemExit("Unexpected ABI set")
        for abi in abis:
            for name in ["libapp", "libwxt_mobile", "libflutter"]:
                if not archive.getinfo(f"lib/{abi}/{name}.so").file_size:
                    raise SystemExit("Missing " + name)
        for info in archive.infolist():
            if info.filename.lower().endswith((".jks", ".wxt.json", ".sqlite3", ".key", ".env")):
                raise SystemExit("Private data in APK")
            data = archive.read(info)
            if any(s in data for s in (bytes(Path.home()), bytes(ROOT),
                                        b"dev/flutter/plugins/integration_test")):
                raise SystemExit("Local build path or test plugin in APK")
    print("Local test APK", apk)


def ios(simulator):
    if sys.platform != "darwin" or platform.machine() != "arm64":
        raise SystemExit("The iOS build currently expects an Apple Silicon Mac.")
    target = "aarch64-apple-ios" + ("-sim" if simulator else "")
    sdk = "iphonesimulator" if simulator else "iphoneos"
    env = os.environ.copy()
    env["SDKROOT"] = subprocess.check_output(
        ["xcrun", "--sdk", sdk, "--show-sdk-path"], text=True
    ).strip()
    env["IPHONEOS_DEPLOYMENT_TARGET"] = "15.0"
    lib = cargo(target, env) / "libwxt_mobile.a"
    out = APP / "ios/Native" / sdk
    out.mkdir(exist_ok=True, parents=True)
    shutil.copy2(lib, out / lib.name)
    print("Ready", target)


def verify_iphone(bundle):
    binary = bundle / "Runner"
    for framework in ("App", "Flutter"):
        path = bundle / "Frameworks" / (framework + ".framework") / framework
        if not path.is_file() or not path.stat().st_size:
            raise SystemExit("Missing iOS framework " + framework)
    exports = subprocess.check_output(["xcrun", "dyld_info", "-exports", binary], text=True)
    names = {line.split()[-1] for line in exports.splitlines() if line.strip()}
    if not {"_wxt_call", "_wxt_free"} <= names:
        raise SystemExit("Missing dynamic Rust FFI exports in iOS release binary")
    with (bundle / "Info.plist").open("rb") as file:
        info = plistlib.load(file)
    if (info.get("CFBundleIdentifier") != "org.wenxingtu.mobile" or
            info.get("DTPlatformName") != "iphoneos"):
        raise SystemExit("Unexpected iOS application or platform")
    for item in bundle.rglob("*"):
        if not item.is_file():
            continue
        name = item.name.lower()
        if (name.endswith((".key", ".db", ".p12", ".pfx", ".pem", ".wxt.json", ".mobileprovision"))
                or ".sqlite" in name or name.startswith(".env") or name == "kernel_blob.bin"):
            raise SystemExit("Private file or debug kernel in iOS bundle")
        content = item.read_bytes()
        if (content.startswith(b"SQLite format 3\0") or name.endswith((".db-wal", ".db-shm"))
                or re.search(rb'"format"\s*:\s*"wenxingtu\.student"', content)):
            raise SystemExit("Student data in iOS bundle")
        if any(s in content for s in (bytes(Path.home()), bytes(ROOT),
                                      b"IntegrationTestPlugin", b"plugins.flutter.io/integration_test")):
            raise SystemExit("Local build path or test plugin in iOS bundle")


def locked_packages(root):
    # Compare complete Pub-generated entries, including source, version and
    # checksum. The release manifest may drop test packages, never change pins.
    text = (root / "pubspec.lock").read_text(encoding="utf-8")
    body = text.partition("\npackages:\n")[2].partition("\nsdks:\n")[0]
    blocks = re.split(r"(?m)(?=^  [a-zA-Z0-9_]+:\n)", body.strip("\n"))
    entries = {block.strip("\n") for block in blocks if block}
    if not entries or any("\n    version: " not in block for block in entries):
        raise SystemExit("Unrecognized Pub lockfile")
    return entries


def iphone():
    # Flutter currently registers dev-only native plugins in iOS release
    # builds. Never edit the working manifest or reuse a test registrant.
    flutter("pub", "get", "--enforce-lockfile")
    locked = locked_packages(APP)
    output = APP / "build/ios/iphoneos"
    output.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="release-", dir=APP / "build") as directory:
        stage = Path(directory)
        manifest = (APP / "pubspec.yaml").read_text(encoding="utf-8")
        test_plugin = "  integration_test:\n    sdk: flutter\n"
        if manifest.count(test_plugin) != 1 or test_plugin not in manifest.partition("dev_dependencies:")[2]:
            raise SystemExit("Check the integration_test entry in pubspec.yaml")
        (stage / "pubspec.yaml").write_text(manifest.replace(test_plugin, ""), encoding="utf-8")
        shutil.copy2(APP / "pubspec.lock", stage)
        shutil.copytree(APP / "lib", stage / "lib")
        ios_root = stage / "ios"
        shutil.copytree(APP / "ios", ios_root, ignore=shutil.ignore_patterns(
            "xcuserdata", "DerivedData", "Pods", ".symlinks", ".swiftpm", "ephemeral",
            "GeneratedPluginRegistrant.*", "Generated.xcconfig", "flutter_export_environment.sh",
            "FlutterPluginRegistrant", "Native", "build"))
        shutil.copytree(APP / "ios/Native/iphoneos", ios_root / "Native/iphoneos")
        # Keep both Xcode's build and Flutter's -showBuildSettings in the
        # staging area, independent of global DerivedData preferences.
        for project in ("Runner.xcworkspace", "Runner.xcodeproj/project.xcworkspace"):
            settings = ios_root / project / "xcuserdata" / (getpass.getuser() + ".xcuserdatad")
            settings.mkdir(parents=True, exist_ok=True)
            (settings / "WorkspaceSettings.xcsettings").write_bytes(plistlib.dumps({
                "DerivedDataLocationStyle": "AbsolutePath",
                "DerivedDataCustomLocation": str(stage / "build/XcodeDerivedData"),
            }))
        flutter("pub", "get", "--offline", cwd=stage)
        if not locked_packages(stage) <= locked:
            raise SystemExit("iOS release changed a pinned Flutter dependency")
        flutter("build", "ios", "--no-pub", "--release", "--no-codesign", cwd=stage)
        bundle = stage / "build/ios/iphoneos/Runner.app"
        # Remove object-file paths from this unsigned output before signing.
        subprocess.run(["xcrun", "strip", "-S", "-x", bundle / "Runner"], check=True)
        verify_iphone(bundle)
        destination = output / bundle.name
        previous = stage / "previous.app"
        if destination.exists():
            destination.rename(previous)
        try:
            bundle.rename(destination)
        except BaseException:
            if previous.exists():
                previous.rename(destination)
            raise
        print("Verified unsigned iOS build", destination)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=["android", "apk", "ios", "simulator", "iphone", "host", "test"])
    args = parser.parse_args()
    if args.mode in ("android", "apk"):
        android()
        if args.mode == "apk":
            # The plugin registrant must be regenerated in release mode after
            # a device test so it cannot reference the test-only plugin.
            flutter("build", "apk", "--release", "--target-platform", "android-arm64,android-x64")
            verify_apk()
    elif args.mode in ("ios", "simulator", "iphone"):
        ios(args.mode == "simulator")
        if args.mode == "iphone":
            iphone()
    else:
        env = os.environ.copy()
        out = cargo("", env, False)
        library = {"darwin": "libwxt_mobile.dylib", "linux": "libwxt_mobile.so",
                   "win32": "wxt_mobile.dll"}[sys.platform]
        env["WXT_TEST_LIB"] = str(out / library)
        if args.mode == "test":
            flutter("pub", "get", env=env)
            flutter("analyze", "--no-pub", env=env)
            flutter("test", "--no-pub", "--reporter", "expanded", env=env)
        else:
            print(out / library)


if __name__ == "__main__":
    main()
