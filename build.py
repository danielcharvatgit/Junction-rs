#!/usr/bin/env python3
"""Build Junction Rust packages with whatever tools this machine has.

    ./build.py                 build packages for this operating system
    ./build.py all             build every target that can be built here
    ./build.py --all           same as 'all'
    ./build.py help            show this help
    ./build.py deb appimage    build the selected targets

Targets:
    binary      release executable for this machine
    deb         Debian/Ubuntu package (dpkg-deb)
    arch        Arch Linux package (makepkg, or Docker with --docker)
    flatpak     Flatpak bundle (flatpak-builder or org.flatpak.Builder)
    appimage    AppImage (appimagetool; --download-tools fetches it)
    exe         Windows executable (native or cross-compiled with mingw-w64)
    installer   Windows installer (Inno Setup: ISCC.exe, native or via Wine)
    macos-app   macOS .app bundle (macOS only)
    dmg         macOS disk image (hdiutil, macOS only)
    pkg         macOS installer package (pkgbuild, macOS only)
    apk         Android app (Docker: JDK, Android SDK + NDK, Gradle in a
                container, like Luminance-rs; arm64-v8a, armeabi-v7a, x86_64)
    android-test  run the Android app's Rust core (JNI) and keyboard
                navigation in this machine's JVM (JDK)

Everything is written to dist/ (change with --out). Only the Python
standard library is needed; Pillow is used for icons when available.
"""

from __future__ import annotations

import argparse
import json
import os
import platform
import re
import shutil
import stat
import subprocess
import sys
import tarfile
import tempfile
import urllib.request
from dataclasses import dataclass, field
from pathlib import Path
from typing import Callable, Dict, List, Optional, Tuple

ROOT = Path(__file__).resolve().parent
APP_ID = "cz.junction_rs.Junction_Rs"
# macOS bundle identifiers can't contain "_".
MACOS_ID = "cz.junction-rs.Junction-Rs"
# Shown to people / used for packages, executables and file names.
NAME = "Junction Rust"
PKG = "junction-rs"
WINDOWS_TARGET = "x86_64-pc-windows-gnu"
APPIMAGETOOL_URL = (
    "https://github.com/AppImage/appimagetool/releases/download/continuous/"
    "appimagetool-{arch}.AppImage"
)
CACHE = Path(os.environ.get("XDG_CACHE_HOME", Path.home() / ".cache")) / "junction-build"

# Files installed on Linux: (source relative to ROOT, destination under /usr)
LINUX_DATA = [
    ("data/cz.junction_rs.Junction_Rs.desktop", "share/applications/cz.junction_rs.Junction_Rs.desktop"),
    ("data/cz.junction_rs.Junction_Rs.metainfo.xml", "share/metainfo/cz.junction_rs.Junction_Rs.metainfo.xml"),
    ("data/icons/cz.junction_rs.Junction_Rs.svg", "share/icons/hicolor/scalable/apps/cz.junction_rs.Junction_Rs.svg"),
    (
        "data/icons/cz.junction_rs.Junction_Rs-symbolic.svg",
        "share/icons/hicolor/symbolic/apps/cz.junction_rs.Junction_Rs-symbolic.svg",
    ),
]


# ----------------------------------------------------------------------------
# Helpers


class BuildError(Exception):
    pass


VERBOSE = False


def log(message: str) -> None:
    print(f"==> {message}", flush=True)


def run(cmd: List[str], cwd: Optional[Path] = None, env: Optional[Dict[str, str]] = None) -> None:
    printable = " ".join(shlex_quote(str(c)) for c in cmd)
    print(f"  $ {printable}", flush=True)
    full_env = dict(os.environ)
    if env:
        full_env.update(env)
    result = subprocess.run([str(c) for c in cmd], cwd=cwd, env=full_env)
    if result.returncode != 0:
        raise BuildError(f"command failed ({result.returncode}): {printable}")


def output(cmd: List[str]) -> Optional[str]:
    try:
        return subprocess.run(
            cmd, capture_output=True, text=True, check=True
        ).stdout.strip()
    except (OSError, subprocess.CalledProcessError):
        return None


def shlex_quote(s: str) -> str:
    if re.fullmatch(r"[\w@%+=:,./-]+", s):
        return s
    return "'" + s.replace("'", "'\"'\"'") + "'"


def which(name: str) -> Optional[str]:
    return shutil.which(name)


def version() -> str:
    text = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    match = re.search(r'^version\s*=\s*"([^"]+)"', text, re.MULTILINE)
    if not match:
        raise BuildError("version not found in Cargo.toml")
    return match.group(1)


def host_os() -> str:
    return {"Linux": "linux", "Windows": "windows", "Darwin": "macos"}.get(
        platform.system(), platform.system().lower()
    )


def arch() -> str:
    machine = platform.machine().lower()
    return {"amd64": "x86_64", "arm64": "aarch64"}.get(machine, machine)


def os_release() -> Dict[str, str]:
    values: Dict[str, str] = {}
    for path in ("/etc/os-release", "/usr/lib/os-release"):
        try:
            for line in Path(path).read_text(encoding="utf-8").splitlines():
                if "=" in line and not line.startswith("#"):
                    key, value = line.split("=", 1)
                    values[key] = value.strip().strip('"')
            break
        except OSError:
            continue
    return values


def render(template: Path, dest: Path, values: Dict[str, str]) -> Path:
    text = template.read_text(encoding="utf-8")
    for key, value in values.items():
        text = text.replace(f"@{key}@", value)
    leftover = re.findall(r"@[A-Z_]+@", text)
    if leftover:
        raise BuildError(f"{template}: unreplaced placeholders {leftover}")
    dest.parent.mkdir(parents=True, exist_ok=True)
    dest.write_text(text, encoding="utf-8")
    return dest


def install(src: Path, dest: Path, mode: int = 0o644) -> None:
    dest.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(src, dest)
    dest.chmod(mode)


def clean_dir(path: Path) -> Path:
    if path.exists():
        shutil.rmtree(path)
    path.mkdir(parents=True)
    return path


# Peak memory of one rustc job; the final fat-LTO link of junction-rs needs
# about 1.1 GiB on its own (measured with /usr/bin/time -v).
GIB_PER_JOB = 1.5
# Below this, use thin LTO and more codegen units: a little slower binary,
# much less memory than `lto = true` + `codegen-units = 1`.
LOW_MEMORY_GIB = 6.0
# Below this, no LTO at all. With one job and 16 codegen units the build
# peaks at about 0.85 GiB (measured, thin LTO and no LTO alike): one job is
# what keeps the build alive on a machine with ~1 GiB available; no LTO
# just makes the final link shorter there.
VERY_LOW_MEMORY_GIB = 2.5


def mem_available_gib() -> Optional[float]:
    """MemAvailable from /proc/meminfo (Linux), in GiB."""
    try:
        for line in Path("/proc/meminfo").read_text(encoding="utf-8").splitlines():
            if line.startswith("MemAvailable:"):
                return int(line.split()[1]) / (1024 * 1024)
    except (OSError, ValueError, IndexError):
        pass
    return None


def cargo_limits(mem_gib: Optional[float], cpus: int, jobs: Optional[int] = None) -> Dict[str, str]:
    """Cargo environment that keeps a release build within the memory.

    Building with every core and fat LTO got the flatpak build OOM-killed
    (exit code 137) on a small machine.
    """
    env: Dict[str, str] = {}
    cpus = max(1, cpus)
    if jobs is None and mem_gib is not None:
        jobs = int(mem_gib // GIB_PER_JOB)
    if jobs is not None:
        env["CARGO_BUILD_JOBS"] = str(min(max(1, jobs), cpus))
    if mem_gib is not None and mem_gib < LOW_MEMORY_GIB:
        env["CARGO_PROFILE_RELEASE_LTO"] = "false" if mem_gib < VERY_LOW_MEMORY_GIB else "thin"
        env["CARGO_PROFILE_RELEASE_CODEGEN_UNITS"] = "16"
    return env


def build_limits(jobs: Optional[int] = None) -> Dict[str, str]:
    """`cargo_limits` for this machine; CARGO_* variables set by the user win."""
    env = cargo_limits(mem_available_gib(), os.cpu_count() or 1, jobs)
    return {k: v for k, v in env.items() if k not in os.environ}


def pillow():
    try:
        from PIL import Image  # type: ignore

        return Image
    except ImportError:
        return None


# ----------------------------------------------------------------------------
# Build context


@dataclass
class Context:
    out: Path
    release: bool = True
    download_tools: bool = False
    docker: bool = False
    jobs: Optional[int] = None
    target_dir: Path = field(default_factory=lambda: ROOT / "target")
    _built: Dict[str, Path] = field(default_factory=dict)

    @property
    def profile(self) -> str:
        return "release" if self.release else "debug"

    @property
    def version(self) -> str:
        return version()

    def cargo(self, *args: str, target: Optional[str] = None, env: Optional[Dict[str, str]] = None) -> None:
        cmd = ["cargo", "build", "--locked"]
        if self.release:
            cmd.append("--release")
        if target:
            cmd += ["--target", target]
        cmd += list(args)
        full_env = {"CARGO_TARGET_DIR": str(self.target_dir)}
        full_env.update(build_limits(self.jobs))
        full_env.update(env or {})
        run(cmd, cwd=ROOT, env=full_env)

    def native_binary(self) -> Path:
        """Build (once) the executable for this machine."""
        if "native" not in self._built:
            log(f"cargo build ({self.profile})")
            self.cargo()
            name = f"{PKG}.exe" if host_os() == "windows" else PKG
            path = self.target_dir / self.profile / name
            if not path.exists():
                raise BuildError(f"{path} was not produced")
            self._built["native"] = path
        return self._built["native"]

    def windows_binary(self) -> Path:
        if "windows" not in self._built:
            if host_os() == "windows":
                self._built["windows"] = self.native_binary()
            else:
                log(f"cargo build --target {WINDOWS_TARGET} ({self.profile})")
                self.cargo(target=WINDOWS_TARGET)
                path = self.target_dir / WINDOWS_TARGET / self.profile / f"{PKG}.exe"
                if not path.exists():
                    raise BuildError(f"{path} was not produced")
                self._built["windows"] = path
        return self._built["windows"]

    def stage_linux(self, root: Path, prefix: str = "usr") -> None:
        """Install the Linux file layout under root/prefix."""
        install(self.native_binary(), root / prefix / "bin" / PKG, 0o755)
        for src, dest in LINUX_DATA:
            install(ROOT / src, root / prefix / dest)
        # Packages must not depend on the builder's umask.
        for path in [root, *root.rglob("*")]:
            if path.is_dir() and stat.S_IMODE(path.stat().st_mode) != 0o755:
                try:
                    path.chmod(0o755)
                except PermissionError as err:
                    # A shared checkout owned by another user: use --out.
                    raise BuildError(f"cannot set the mode of {path} ({err}); build with --out DIR in a directory you own") from err


# ----------------------------------------------------------------------------
# Targets


@dataclass
class Target:
    name: str
    description: str
    check: Callable[[Context], Optional[str]]  # None if buildable, else the reason
    build: Callable[[Context], List[Path]]


def need_linux(_: Context) -> Optional[str]:
    return None if host_os() == "linux" else "needs Linux"


def need_macos(_: Context) -> Optional[str]:
    return None if host_os() == "macos" else "needs macOS"


def required_rust() -> Optional[tuple]:
    text = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    match = re.search(r'^rust-version\s*=\s*"(\d+)\.(\d+)', text, re.MULTILINE)
    return (int(match.group(1)), int(match.group(2))) if match else None


def need_cargo() -> Optional[str]:
    if not which("cargo"):
        return "cargo not found (install Rust: https://rustup.rs)"
    found = output(["rustc", "--version"]) or ""
    match = re.search(r"(\d+)\.(\d+)", found)
    required = required_rust()
    if match and required and (int(match.group(1)), int(match.group(2))) < required:
        return (
            f"rustc {match.group(1)}.{match.group(2)} is too old, Rust "
            f"{required[0]}.{required[1]}+ is needed (https://rustup.rs)"
        )
    return None


def first(*reasons: Optional[str]) -> Optional[str]:
    return next((r for r in reasons if r), None)


# binary ---------------------------------------------------------------------


def check_binary(ctx: Context) -> Optional[str]:
    return need_cargo()


def build_binary(ctx: Context) -> List[Path]:
    binary = ctx.native_binary()
    suffix = ".exe" if host_os() == "windows" else ""
    dest = ctx.out / f"{PKG}-{ctx.version}-{host_os()}-{arch()}{suffix}"
    install(binary, dest, 0o755)
    return [dest]


# deb ------------------------------------------------------------------------


def deb_arch() -> str:
    return output(["dpkg", "--print-architecture"]) or {"x86_64": "amd64", "aarch64": "arm64"}.get(
        arch(), arch()
    )


def check_deb(ctx: Context) -> Optional[str]:
    return first(need_linux(ctx), need_cargo(), None if which("dpkg-deb") else "dpkg-deb not found")


def build_deb(ctx: Context) -> List[Path]:
    work = clean_dir(ctx.out / "work" / "deb")
    ctx.stage_linux(work)
    size_kb = sum(f.stat().st_size for f in work.rglob("*") if f.is_file()) // 1024
    control = work / "DEBIAN" / "control"
    control.parent.mkdir(parents=True)
    # winit/glow load these at runtime with dlopen, so dpkg-shlibdeps can't
    # find them: list them explicitly.
    control.write_text(
        f"""Package: {PKG}
Version: {ctx.version}
Section: utils
Priority: optional
Architecture: {deb_arch()}
Maintainer: Sonny Piers <sonny@fastmail.net>
Installed-Size: {size_kb}
Depends: libc6, libgcc-s1, libgl1, libegl1, libxkbcommon0, libxkbcommon-x11-0, libwayland-client0, libwayland-egl1, libx11-6, libxcursor1, libxrandr2, libxi6
Recommends: xdg-utils, libglib2.0-bin
Homepage: https://junction.sonny.re
Description: Choose the application to open files and links
 {NAME} pops up when you open a link or a file and lets you pick the
 application (or browser profile) to open it with.
""",
        encoding="utf-8",
    )
    postinst = work / "DEBIAN" / "postinst"
    postinst.write_text(
        "#!/bin/sh\nset -e\n"
        "command -v update-desktop-database >/dev/null && update-desktop-database -q /usr/share/applications || true\n"
        "command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -qtf /usr/share/icons/hicolor || true\n",
        encoding="utf-8",
    )
    postinst.chmod(0o755)
    dest = ctx.out / f"{PKG}_{ctx.version}_{deb_arch()}.deb"
    run(["dpkg-deb", "--root-owner-group", "--build", str(work), str(dest)])
    return [dest]


# arch -----------------------------------------------------------------------


def docker_ok() -> bool:
    return bool(which("docker")) and output(["docker", "info", "--format", "{{.ServerVersion}}"]) is not None


def check_arch(ctx: Context) -> Optional[str]:
    if which("makepkg"):
        return need_cargo()
    if ctx.docker:
        return None if docker_ok() else "--docker given but Docker is not usable"
    reason = "makepkg not found"
    if docker_ok():
        reason += " (Docker is available: add --docker to build in an archlinux container)"
    return reason


def source_tarball(dest: Path, prefix: str) -> Path:
    """Tarball of the sources (git ls-files when possible, else a filtered copy)."""
    files: List[str]
    listed = output(["git", "-C", str(ROOT), "ls-files", "--cached", "--others", "--exclude-standard"])
    if listed:
        files = [f for f in listed.splitlines() if (ROOT / f).is_file()]
    else:
        skip = {"target", "dist", ".git", "node_modules", ".flatpak-builder"}
        files = [
            str(p.relative_to(ROOT))
            for p in ROOT.rglob("*")
            if p.is_file() and not (set(p.relative_to(ROOT).parts) & skip)
        ]
    # The original GJS sources are not needed for the Rust build.
    files = [f for f in files if not f.startswith(("legacy/", "dist/", "target/"))]
    with tarfile.open(dest, "w:gz") as tar:
        for name in sorted(files):
            tar.add(ROOT / name, arcname=f"{prefix}/{name}")
    return dest


def build_arch(ctx: Context) -> List[Path]:
    work = clean_dir(ctx.out / "work" / "arch")
    render(ROOT / "packaging/arch/PKGBUILD.in", work / "PKGBUILD", {"VERSION": ctx.version.replace("-", "_")})
    pkgver = ctx.version.replace("-", "_")
    source_tarball(work / f"{PKG}-{pkgver}.tar.gz", f"{PKG}-{pkgver}")
    if which("makepkg"):
        # Missing dependencies make makepkg stop with a list of what to install.
        run(["makepkg", "--force", "--cleanbuild"], cwd=work)
    else:
        # makepkg refuses to run as root: build as an unprivileged user.
        script = (
            "set -e; pacman -Syu --noconfirm --needed base-devel cargo libxkbcommon wayland libx11 "
            "libxcursor libxrandr libxi libglvnd >/dev/null; "
            "useradd -m builder; cp -r /src /home/builder/pkg; chown -R builder /home/builder/pkg; "
            "su builder -c 'cd /home/builder/pkg && makepkg --force --nodeps'; "
            "cp /home/builder/pkg/*.pkg.tar.* /src/"
        )
        run(["docker", "run", "--rm", "-v", f"{work}:/src", "archlinux:latest", "bash", "-c", script])
    packages = sorted(work.glob("*.pkg.tar.*"))
    if not packages:
        raise BuildError("makepkg produced no package")
    results = []
    for package in packages:
        dest = ctx.out / package.name
        shutil.copy2(package, dest)
        results.append(dest)
    return results


# flatpak --------------------------------------------------------------------


def flatpak_builder() -> Optional[List[str]]:
    if which("flatpak-builder"):
        return ["flatpak-builder"]
    if which("flatpak") and output(["flatpak", "info", "org.flatpak.Builder"]) is not None:
        return ["flatpak", "run", "org.flatpak.Builder"]
    return None


def check_flatpak(ctx: Context) -> Optional[str]:
    if need_linux(ctx):
        return need_linux(ctx)
    if not which("flatpak"):
        return "flatpak not found"
    if not flatpak_builder():
        return "flatpak-builder not found (flatpak install flathub org.flatpak.Builder)"
    return None


# Private notes: never copied into the Flatpak build.
FLATPAK_EXCLUDED_NAME = "plan.txt"


def flatpak_manifest(template: str, root: Path, env: Dict[str, str]) -> str:
    """The manifest used for the build: sources from `root` without files
    named plan.txt, and the cargo memory limits added to the build environment."""
    source = "        path: ../..\n"
    if source not in template:
        raise BuildError("flatpak manifest: source 'path: ../..' not found")
    text = template.replace(source, f"        path: {json_quote(str(root))}\n")
    head, skip_marker, entries = text.partition("        skip:\n")
    if not skip_marker:
        raise BuildError("flatpak manifest: source 'skip' not found")
    # "skip" takes paths, not patterns: list the files in subdirectories too.
    skipped = set(re.findall(r"^          - (.+)$", entries, re.MULTILINE))
    extra = []
    for folder, dirs, files in os.walk(root):
        here = Path(folder).relative_to(root)
        # A link to a directory is listed in dirs.
        names = files + [d for d in dirs if (Path(folder) / d).is_symlink()]
        dirs[:] = [d for d in dirs if (here / d).as_posix() not in skipped]
        path = (here / FLATPAK_EXCLUDED_NAME).as_posix()
        if FLATPAK_EXCLUDED_NAME in names and path not in skipped:
            extra.append(path)
    text = head + skip_marker + "".join(f"          - {json_quote(p)}\n" for p in sorted(extra)) + entries
    marker = "  env:\n"
    if marker not in text:
        raise BuildError("flatpak manifest: build-options env not found")
    lines = "".join(f"    {key}: {json_quote(value)}\n" for key, value in sorted(env.items()))
    return text.replace(marker, marker + lines, 1)


def json_quote(value: str) -> str:
    # JSON strings are valid YAML scalars, except for escaped surrogate pairs.
    return json.dumps(value, ensure_ascii=False)


def build_flatpak(ctx: Context) -> List[Path]:
    builder = flatpak_builder()
    assert builder
    # flatpak-builder needs a local filesystem (ostree, hard links), and
    # org.flatpak.Builder runs sandboxed with a private /tmp: keep its
    # directories in the user cache rather than in --out.
    work = CACHE / "flatpak"
    work.mkdir(parents=True, exist_ok=True)
    limits = build_limits(ctx.jobs)
    # Variables the user set are passed on too: flatpak-builder doesn't
    # forward the environment into the build sandbox.
    for key in ("CARGO_BUILD_JOBS", "CARGO_PROFILE_RELEASE_LTO", "CARGO_PROFILE_RELEASE_CODEGEN_UNITS"):
        if key in os.environ:
            limits[key] = os.environ[key]
    log("flatpak cargo limits: " + (", ".join(f"{k}={v}" for k, v in sorted(limits.items())) or "none"))
    manifest = work / f"{APP_ID}.yml"
    manifest.write_text(
        flatpak_manifest(
            (ROOT / f"packaging/flatpak/{APP_ID}.yml").read_text(encoding="utf-8"),
            ROOT,
            limits,
        ),
        encoding="utf-8",
    )
    repo = work / "repo"
    run(
        builder
        + [
            "--user",
            "--force-clean",
            "--disable-rofiles-fuse",
            "--install-deps-from=flathub",
            f"--state-dir={work / 'state'}",
            f"--repo={repo}",
            str(work / "build"),
            str(manifest),
        ],
        cwd=ROOT,
    )
    dest = ctx.out / f"{PKG}-{ctx.version}.flatpak"
    run(
        [
            "flatpak",
            "build-bundle",
            "--runtime-repo=https://flathub.org/repo/flathub.flatpakrepo",
            str(repo),
            str(dest),
            APP_ID,
        ]
    )
    return [dest]


# appimage -------------------------------------------------------------------


def appimagetool() -> Optional[str]:
    for name in ("appimagetool", f"appimagetool-{arch()}.AppImage"):
        if which(name):
            return which(name)
    cached = CACHE / f"appimagetool-{arch()}.AppImage"
    return str(cached) if cached.exists() else None


def check_appimage(ctx: Context) -> Optional[str]:
    if need_linux(ctx):
        return need_linux(ctx)
    if appimagetool() or ctx.download_tools:
        return need_cargo()
    return "appimagetool not found (add --download-tools to fetch it)"


def download(url: str, dest: Path) -> Path:
    log(f"downloading {url}")
    dest.parent.mkdir(parents=True, exist_ok=True)
    tmp = dest.with_suffix(".part")
    with urllib.request.urlopen(url, timeout=60) as response, open(tmp, "wb") as f:
        shutil.copyfileobj(response, f)
    tmp.rename(dest)
    dest.chmod(dest.stat().st_mode | stat.S_IXUSR)
    return dest


def build_appimage(ctx: Context) -> List[Path]:
    tool = appimagetool()
    if not tool:
        tool = str(download(APPIMAGETOOL_URL.format(arch=arch()), CACHE / f"appimagetool-{arch()}.AppImage"))
    appdir = clean_dir(ctx.out / "work" / f"{PKG}.AppDir")
    ctx.stage_linux(appdir)
    shutil.copy2(ROOT / "data/cz.junction_rs.Junction_Rs.desktop", appdir / "cz.junction_rs.Junction_Rs.desktop")
    shutil.copy2(ROOT / "data/icons/cz.junction_rs.Junction_Rs.svg", appdir / "cz.junction_rs.Junction_Rs.svg")
    shutil.copy2(ROOT / "data/icons/cz.junction_rs.Junction_Rs.png", appdir / ".DirIcon")
    apprun = appdir / "AppRun"
    apprun.write_text(
        '#!/bin/sh\nHERE="$(dirname "$(readlink -f "$0")")"\nexec "$HERE/usr/bin/' + PKG + '" "$@"\n',
        encoding="utf-8",
    )
    apprun.chmod(0o755)
    dest = ctx.out / f"{PKG}-{ctx.version}-{arch()}.AppImage"
    # Extract-and-run works without FUSE (containers, CI).
    run([tool, str(appdir), str(dest)], env={"ARCH": arch(), "APPIMAGE_EXTRACT_AND_RUN": "1"})
    return [dest]


# windows --------------------------------------------------------------------


def check_exe(ctx: Context) -> Optional[str]:
    if need_cargo():
        return need_cargo()
    if host_os() == "windows":
        return None
    if host_os() != "linux":
        return "cross-compiling needs Linux or Windows"
    installed = output(["rustup", "target", "list", "--installed"])
    if installed is None:
        return f"rustup not found (needed for the {WINDOWS_TARGET} target)"
    if WINDOWS_TARGET not in installed.split():
        return f"Rust target missing: rustup target add {WINDOWS_TARGET}"
    if not which("x86_64-w64-mingw32-gcc"):
        return "mingw-w64 not found (e.g. apt install gcc-mingw-w64-x86-64)"
    return None


def build_exe(ctx: Context) -> List[Path]:
    dest = ctx.out / f"{PKG}-{ctx.version}-windows-x86_64.exe"
    install(ctx.windows_binary(), dest, 0o755)
    return [dest]


def iscc() -> Optional[List[str]]:
    if host_os() == "windows":
        for base in (os.environ.get("ProgramFiles(x86)"), os.environ.get("ProgramFiles")):
            if base and (Path(base) / "Inno Setup 6" / "ISCC.exe").exists():
                return [str(Path(base) / "Inno Setup 6" / "ISCC.exe")]
        return [which("ISCC.exe")] if which("ISCC.exe") else None
    if which("iscc"):
        return [which("iscc")]  # type: ignore[list-item]
    if which("wine"):
        prefix = Path(os.environ.get("WINEPREFIX", Path.home() / ".wine"))
        for sub in ("Program Files (x86)", "Program Files"):
            exe = prefix / "drive_c" / sub / "Inno Setup 6" / "ISCC.exe"
            if exe.exists():
                return ["wine", str(exe)]
    return None


def check_installer(ctx: Context) -> Optional[str]:
    reason = check_exe(ctx)
    if reason:
        return reason
    if not iscc():
        return "Inno Setup not found (ISCC.exe; on Linux install it under Wine)"
    return None


def to_iscc_path(path: Path, wine: bool) -> str:
    if not wine:
        return str(path)
    converted = output(["winepath", "-w", str(path)])
    return converted or "Z:" + str(path).replace("/", "\\")


def windows_icon(dest: Path) -> Optional[Path]:
    image = pillow()
    if not image:
        return None
    img = image.open(ROOT / "data/icons/cz.junction_rs.Junction_Rs.png")
    img.save(dest, sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
    return dest


def build_installer(ctx: Context) -> List[Path]:
    command = iscc()
    assert command
    wine = command[0] == "wine"
    work = clean_dir(ctx.out / "work" / "installer")
    exe = ctx.windows_binary()
    icon = windows_icon(work / f"{PKG}.ico")
    name = f"{PKG}-{ctx.version}-windows-x86_64-setup"
    script = render(
        ROOT / "packaging/windows/junction-rs.iss.in",
        work / f"{PKG}.iss",
        {
            "VERSION": ctx.version,
            "EXE": to_iscc_path(exe, wine),
            "LICENSE": to_iscc_path(ROOT / "COPYING", wine),
            "OUTDIR": to_iscc_path(ctx.out.resolve(), wine),
            "OUTNAME": name,
            "ICON_LINE": f"SetupIconFile={to_iscc_path(icon, wine)}" if icon else "",
        },
    )
    run(command + [to_iscc_path(script, wine)])
    dest = ctx.out / f"{name}.exe"
    if not dest.exists():
        raise BuildError(f"{dest} was not produced")
    return [dest]


# macos ----------------------------------------------------------------------


def check_macos_app(ctx: Context) -> Optional[str]:
    return first(need_macos(ctx), need_cargo())


def macos_icon(resources: Path) -> None:
    """Make junction-rs.icns with sips + iconutil (both ship with macOS)."""
    if not (which("sips") and which("iconutil")):
        return
    with tempfile.TemporaryDirectory() as tmp:
        iconset = Path(tmp) / f"{PKG}.iconset"
        iconset.mkdir()
        src = ROOT / "data/icons/cz.junction_rs.Junction_Rs.png"
        for size in (16, 32, 128, 256, 512):
            for scale in (1, 2):
                px = size * scale
                if px > 512:
                    continue
                suffix = "@2x" if scale == 2 else ""
                run(["sips", "-z", str(px), str(px), str(src), "--out", str(iconset / f"icon_{size}x{size}{suffix}.png")])
        run(["iconutil", "-c", "icns", str(iconset), "-o", str(resources / f"{PKG}.icns")])


def build_macos_app(ctx: Context) -> List[Path]:
    key = "macos-app"
    if key in ctx._built:
        return [ctx._built[key]]
    app = ctx.out / f"{NAME}.app"
    if app.exists():
        shutil.rmtree(app)
    contents = app / "Contents"
    install(ctx.native_binary(), contents / "MacOS" / PKG, 0o755)
    render(ROOT / "packaging/macos/Info.plist.in", contents / "Info.plist", {"VERSION": ctx.version})
    (contents / "Resources").mkdir(parents=True, exist_ok=True)
    macos_icon(contents / "Resources")
    if which("codesign"):
        # Ad-hoc signature: required to run on Apple Silicon.
        run(["codesign", "--force", "--deep", "--sign", "-", str(app)])
    ctx._built[key] = app
    return [app]


def check_dmg(ctx: Context) -> Optional[str]:
    return first(check_macos_app(ctx), None if which("hdiutil") else "hdiutil not found")


def build_dmg(ctx: Context) -> List[Path]:
    app = build_macos_app(ctx)[0]
    with tempfile.TemporaryDirectory() as tmp:
        staging = Path(tmp) / NAME
        staging.mkdir()
        shutil.copytree(app, staging / f"{NAME}.app", symlinks=True)
        (staging / "Applications").symlink_to("/Applications")
        dest = ctx.out / f"{PKG}-{ctx.version}.dmg"
        if dest.exists():
            dest.unlink()
        run(["hdiutil", "create", "-volname", NAME, "-srcfolder", str(staging), "-ov", "-format", "UDZO", str(dest)])
    return [dest]


def check_pkg(ctx: Context) -> Optional[str]:
    return first(check_macos_app(ctx), None if which("pkgbuild") else "pkgbuild not found")


def build_pkg(ctx: Context) -> List[Path]:
    app = build_macos_app(ctx)[0]
    dest = ctx.out / f"{PKG}-{ctx.version}.pkg"
    run(
        [
            "pkgbuild",
            "--component",
            str(app),
            "--install-location",
            "/Applications",
            "--identifier",
            MACOS_ID,
            "--version",
            ctx.version,
            str(dest),
        ]
    )
    return [dest]


# android --------------------------------------------------------------------
# Like Luminance-rs: the APK is built by Gradle in a container with the JDK,
# the Android SDK + NDK, Gradle and Rust (android/docker/Dockerfile; building
# the image accepts the Android SDK licenses), by android/docker/build-apk.sh.

ANDROID_DIR = ROOT / "android"
ANDROID_IMAGE = "junction-rs-build-android"
ANDROID_VOLUME = "junction-rs-target-" + ANDROID_IMAGE
# What build-apk.sh needs from the repository.
ANDROID_SOURCES = ["Cargo.toml", "Cargo.lock", "src", "core", "android", "data/icons"]


def check_apk(ctx: Context) -> Optional[str]:
    return None if docker_ok() else "Docker is not usable (docker info failed)"


def stage_android_sources(dest: Path) -> Path:
    """Copy the sources the container needs to a local directory: Docker
    can't bind-mount every filesystem (e.g. an sshfs mount of another user)."""
    if dest.exists():
        shutil.rmtree(dest)
    ignore = shutil.ignore_patterns("target", "build", ".gradle", "jniLibs", "__pycache__")
    for name in ANDROID_SOURCES:
        src = ROOT / name
        if src.is_dir():
            shutil.copytree(src, dest / name, ignore=ignore)
        else:
            install(src, dest / name)
    return dest


def build_apk(ctx: Context) -> List[Path]:
    log(f"Docker image {ANDROID_IMAGE}")
    run(["docker", "build", "-t", ANDROID_IMAGE, "-f", str(ANDROID_DIR / "docker" / "Dockerfile"),
         str(ANDROID_DIR / "docker")])
    work = CACHE / "android"
    src = stage_android_sources(work / "src")
    out = clean_dir(work / "out")
    cmd = ["docker", "run", "--rm", "-v", f"{src}:/src:ro", "-v", f"{out}:/out",
           "-v", f"{ANDROID_VOLUME}:/target", "-e", "CARGO_HOME=/target/cargo-home", "-e", f"VERSION={ctx.version}"]
    keystore = os.environ.get("JUNCTION_KEYSTORE")
    if keystore:
        # A release key: mount its directory, pass the rest of the settings on.
        path = Path(keystore).resolve()
        cmd += ["-v", f"{path.parent}:/keystore:ro", "-e", f"JUNCTION_KEYSTORE=/keystore/{path.name}"]
        for key in ("JUNCTION_KEYSTORE_PASSWORD", "JUNCTION_KEY_ALIAS", "JUNCTION_KEY_PASSWORD"):
            if key in os.environ:
                cmd += ["-e", key]
    uid, gid = os.getuid(), os.getgid()
    run(cmd + [ANDROID_IMAGE, "sh", "-c",
               f"sh /src/android/docker/build-apk.sh && {{ chown -R {uid}:{gid} /out 2>/dev/null || true; }}"])
    name = f"{PKG}-{ctx.version}.apk"
    if not (out / name).exists():
        raise BuildError(f"{name} was not produced")
    dest = ctx.out / name
    shutil.copy2(out / name, dest)
    return [dest]


def java_sources(*dirs: Path) -> List[Path]:
    return sorted(p for d in dirs for p in d.rglob("*.java"))


def jdk_tool(name: str) -> Optional[str]:
    java_home = os.environ.get("JAVA_HOME")
    if java_home:
        for suffix in ("", ".exe"):
            path = Path(java_home) / "bin" / (name + suffix)
            if path.is_file():
                return str(path)
    return which(name)


def need_jdk(*names: str) -> Optional[str]:
    missing = [n for n in names if not jdk_tool(n)]
    return f"JDK tool(s) not found: {', '.join(missing)} (install a JDK 17+)" if missing else None


def host_library_name(stem: str) -> str:
    return {"windows": f"{stem}.dll", "macos": f"lib{stem}.dylib"}.get(host_os(), f"lib{stem}.so")


def check_android_test(ctx: Context) -> Optional[str]:
    return first(need_cargo(), need_jdk("javac", "java"))


def build_android_test(ctx: Context) -> List[Path]:
    """The JNI library for this machine, used by CoreTest.java in a JVM."""
    log(f"cargo build -p junction-android ({ctx.profile})")
    ctx.cargo("-p", "junction-android")
    lib_dir = ctx.target_dir / ctx.profile
    if not (lib_dir / host_library_name("junction_android")).exists():
        raise BuildError(f"{lib_dir / host_library_name('junction_android')} was not produced")
    classes = clean_dir(ctx.out / "work" / "android-test")
    java = ANDROID_DIR / "app" / "src" / "main" / "java" / "cz" / "junction_rs"
    run(
        [
            jdk_tool("javac"), "-encoding", "UTF-8", "-d", str(classes),
            str(java / "Core.java"), str(java / "Nav.java"),
            *[str(p) for p in java_sources(ANDROID_DIR / "test")],
        ]
    )
    run(
        [
            jdk_tool("java"), f"-Djava.library.path={lib_dir}", "-cp", str(classes),
            "cz.junction_rs.CoreTest", ctx.version,
        ]
    )
    return []



TARGETS: List[Target] = [
    Target("binary", "release executable for this machine", check_binary, build_binary),
    Target("deb", "Debian/Ubuntu package", check_deb, build_deb),
    Target("arch", "Arch Linux package", check_arch, build_arch),
    Target("flatpak", "Flatpak bundle", check_flatpak, build_flatpak),
    Target("appimage", "AppImage", check_appimage, build_appimage),
    Target("exe", "Windows executable", check_exe, build_exe),
    Target("installer", "Windows installer (Inno Setup)", check_installer, build_installer),
    Target("macos-app", "macOS application bundle", check_macos_app, build_macos_app),
    Target("dmg", "macOS disk image", check_dmg, build_dmg),
    Target("pkg", "macOS installer package", check_pkg, build_pkg),
    Target("apk", "Android app", check_apk, build_apk),
    Target("android-test", "Android core test (JNI, JVM)", check_android_test, build_android_test),
]
BY_NAME = {t.name: t for t in TARGETS}

# Desktop packages for each host OS. APKs and android-test are intentionally
# excluded: they target Android or run tests rather than package this OS.
OS_TARGETS = {
    "linux": ["binary", "deb", "arch", "flatpak", "appimage"],
    "windows": ["binary", "exe", "installer"],
    "macos": ["binary", "macos-app", "dmg", "pkg"],
}


def select_targets(targets: List[str], all_flag: bool) -> Tuple[List[str], bool]:
    if all_flag or "all" in targets:
        return list(BY_NAME), False
    if targets:
        return targets, True
    return OS_TARGETS.get(host_os(), ["binary"]), False


# ----------------------------------------------------------------------------
# CLI


def describe_host() -> str:
    os_name = host_os()
    if os_name == "linux":
        info = os_release()
        os_name = info.get("PRETTY_NAME", "Linux")
    return f"{os_name} ({arch()})"


def display_path(path: Path, base: Path) -> str:
    try:
        return str(path.relative_to(base))
    except ValueError:
        return str(path)


def list_targets(ctx: Context) -> None:
    print(f"{NAME} {version()} — building on {describe_host()}\n")
    width = max(len(t.name) for t in TARGETS)
    for target in TARGETS:
        reason = target.check(ctx)
        status = "available" if reason is None else f"unavailable: {reason}"
        print(f"  {target.name:<{width}}  {target.description:<34} {status}")
    print(
        "\nUsage: ./build.py [--all | TARGET [TARGET…]]"
        "   (bare builds packages for this OS; see --help)"
    )


def main(argv: List[str]) -> int:
    parser = argparse.ArgumentParser(
        description=f"Build {NAME} packages with the tools available on this machine.",
        epilog="Targets: " + ", ".join(BY_NAME) + ". 'all' or --all builds every available target.",
    )
    parser.add_argument("targets", nargs="*", help="targets to build, or 'all'")
    parser.add_argument("--all", action="store_true", help="build every available target")
    parser.add_argument("--list", action="store_true", help="list targets and their availability")
    parser.add_argument("--out", type=Path, default=ROOT / "dist", help="output directory (default: dist/)")
    parser.add_argument("--debug", action="store_true", help="build without optimizations")
    parser.add_argument("--target-dir", type=Path, help="cargo target directory (default: target/)")
    parser.add_argument("--download-tools", action="store_true", help="download missing tools (appimagetool)")
    parser.add_argument("--docker", action="store_true", help="use Docker for targets that need another distro (arch)")
    parser.add_argument("--keep-going", "-k", action="store_true", help="continue after a failed target")
    parser.add_argument(
        "--jobs",
        "-j",
        type=int,
        help="parallel cargo jobs (default: from available memory, about 1.5 GiB per job)",
    )
    args = parser.parse_args(argv)

    if "help" in args.targets:
        parser.print_help()
        return 0

    ctx = Context(
        out=args.out.resolve(),
        release=not args.debug,
        download_tools=args.download_tools,
        docker=args.docker,
        jobs=args.jobs,
    )
    if args.target_dir:
        ctx.target_dir = args.target_dir.resolve()
    elif os.environ.get("CARGO_TARGET_DIR"):
        ctx.target_dir = Path(os.environ["CARGO_TARGET_DIR"]).resolve()

    if args.list:
        list_targets(ctx)
        return 0

    names, explicit = select_targets(args.targets, args.all)
    unknown = [n for n in names if n not in BY_NAME]
    if unknown:
        parser.error(f"unknown target(s): {', '.join(unknown)}")

    ctx.out.mkdir(parents=True, exist_ok=True)
    results: List[tuple] = []
    failed = False
    for name in dict.fromkeys(names):  # dedupe, keep order
        target = BY_NAME[name]
        reason = target.check(ctx)
        if reason:
            results.append((name, "skipped", reason))
            if explicit:
                failed = True
            continue
        log(f"building {name}")
        try:
            files = target.build(ctx)
            results.append((name, "built", ", ".join(display_path(f, ctx.out) for f in files)))
        except (BuildError, OSError) as err:
            results.append((name, "FAILED", str(err)))
            failed = True
            if not args.keep_going and explicit:
                break

    if not failed:
        # Keep the staging directories after a failure, for debugging.
        shutil.rmtree(ctx.out / "work", ignore_errors=True)
    print(f"\nSummary (output in {ctx.out}):")
    for name, status, detail in results:
        print(f"  {name:<10} {status:<8} {detail}")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
