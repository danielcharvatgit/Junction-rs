"""Tests for build.py: python3 -m unittest discover -s packaging -p 'test_*.py'"""

import importlib.util
import sys
import unittest
from pathlib import Path
from unittest.mock import patch

ROOT = Path(__file__).resolve().parent.parent
spec = importlib.util.spec_from_file_location("build", ROOT / "build.py")
build = importlib.util.module_from_spec(spec)
sys.modules["build"] = build
spec.loader.exec_module(build)


class CargoLimits(unittest.TestCase):
    def test_jobs_follow_memory(self):
        self.assertEqual(build.cargo_limits(3.2, 4)["CARGO_BUILD_JOBS"], "2")
        self.assertEqual(build.cargo_limits(1.0, 4)["CARGO_BUILD_JOBS"], "1")
        self.assertEqual(build.cargo_limits(64.0, 4)["CARGO_BUILD_JOBS"], "4")
        self.assertEqual(build.cargo_limits(7.4, 12)["CARGO_BUILD_JOBS"], "4")

    def test_low_memory_uses_thin_lto(self):
        low = build.cargo_limits(5.9, 4)
        self.assertEqual(low["CARGO_PROFILE_RELEASE_LTO"], "thin")
        self.assertEqual(low["CARGO_PROFILE_RELEASE_CODEGEN_UNITS"], "16")
        high = build.cargo_limits(6.0, 4)
        self.assertNotIn("CARGO_PROFILE_RELEASE_LTO", high)
        self.assertNotIn("CARGO_PROFILE_RELEASE_CODEGEN_UNITS", high)

    def test_explicit_jobs_and_unknown_memory(self):
        self.assertEqual(build.cargo_limits(None, 4), {})
        self.assertEqual(build.cargo_limits(None, 4, jobs=3), {"CARGO_BUILD_JOBS": "3"})
        self.assertEqual(build.cargo_limits(2.0, 4, jobs=9)["CARGO_BUILD_JOBS"], "4")


class FlatpakManifest(unittest.TestCase):
    def test_generated_manifest(self):
        template = (ROOT / "packaging/flatpak/cz.junction_rs.Junction_Rs.yml").read_text(encoding="utf-8")
        text = build.flatpak_manifest(
            template, Path("/src/Junction rs"), {"CARGO_BUILD_JOBS": "2", "CARGO_PROFILE_RELEASE_LTO": "thin"}
        )
        self.assertIn('        path: "/src/Junction rs"\n', text)
        self.assertNotIn("path: ../..", text)
        self.assertIn('  env:\n    CARGO_BUILD_JOBS: "2"\n    CARGO_PROFILE_RELEASE_LTO: "thin"\n', text)
        # The rest of the environment is kept.
        self.assertIn("    CARGO_HOME: /run/build/junction/cargo\n", text)

    def test_plan_txt_is_not_copied(self):
        import tempfile

        template = (ROOT / "packaging/flatpak/cz.junction_rs.Junction_Rs.yml").read_text(encoding="utf-8")
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for name in ("docs/a", "target/x", "emoji 😀", "vendor/.git", "link", ".git"):
                (root / name).mkdir(parents=True)
            (root / "plan.txt").symlink_to("/nonexistent/plan.txt")
            for name in ("docs/a/plan.txt", "docs/myplan.txt", "target/x/plan.txt", "emoji 😀/plan.txt",
                         "vendor/.git/plan.txt", ".git/plan.txt"):
                (root / name).write_text("x")
            (root / "link/plan.txt").symlink_to(root / "docs")
            text = build.flatpak_manifest(template, root, {})
        skip = text.split("        skip:\n")[1].splitlines()
        entries = [line.strip()[2:].strip('"') for line in skip if line.startswith("          - ")]
        # Directories skipped as a whole are not searched.
        self.assertEqual(
            sorted(entries),
            sorted([".git", "target", "dist", ".flatpak-builder", "node_modules", "plan.txt", "docs/a/plan.txt",
                    "emoji 😀/plan.txt", "vendor/.git/plan.txt", "link/plan.txt"]),
        )

    def test_missing_markers(self):
        with self.assertRaises(build.BuildError):
            build.flatpak_manifest("modules: []\n", Path("/x"), {})


class VeryLowMemory(unittest.TestCase):
    def test_lto_off_on_very_low_memory(self):
        # The user's build host: 4 cores, about 1 GiB available, no swap.
        tiny = build.cargo_limits(1.0, 4)
        self.assertEqual(tiny["CARGO_BUILD_JOBS"], "1")
        self.assertEqual(tiny["CARGO_PROFILE_RELEASE_LTO"], "false")
        self.assertEqual(tiny["CARGO_PROFILE_RELEASE_CODEGEN_UNITS"], "16")
        self.assertEqual(build.cargo_limits(4.0, 4)["CARGO_PROFILE_RELEASE_LTO"], "thin")
        self.assertNotIn("CARGO_PROFILE_RELEASE_LTO", build.cargo_limits(8.0, 4))


class Names(unittest.TestCase):
    def test_version_and_names(self):
        self.assertEqual(build.version(), "1.13.2")
        self.assertEqual(build.NAME, "Junction Rust")
        self.assertEqual(build.PKG, "junction-rs")

    def test_rendered_installer(self):
        import tempfile

        with tempfile.TemporaryDirectory() as tmp:
            dest = Path(tmp) / "junction-rs.iss"
            build.render(
                ROOT / "packaging/windows/junction-rs.iss.in",
                dest,
                {"VERSION": build.version(), "EXE": "x.exe", "LICENSE": "COPYING", "OUTDIR": "out",
                 "OUTNAME": "setup", "ICON_LINE": ""},
            )
            text = dest.read_text(encoding="utf-8")
        self.assertIn('#define AppName "Junction Rust"\n', text)
        self.assertIn('#define AppVersion "1.13.2"\n', text)
        self.assertIn('#define AppExe "junction-rs.exe"\n', text)
        self.assertNotIn("@", text.replace("@VERSION@", ""))

    def test_default_targets_match_host_os(self):
        cases = {
            "linux": ["binary", "deb", "arch", "flatpak", "appimage"],
            "windows": ["binary", "exe", "installer"],
            "macos": ["binary", "macos-app", "dmg", "pkg"],
            "other": ["binary"],
        }
        for os_name, expected in cases.items():
            with self.subTest(os_name=os_name), patch.object(build, "host_os", return_value=os_name):
                self.assertEqual(build.select_targets([], False), (expected, False))

    def test_all_target_spellings_select_every_target(self):
        expected = list(build.BY_NAME)
        self.assertEqual(build.select_targets(["all"], False), (expected, False))
        self.assertEqual(build.select_targets([], True), (expected, False))

    def test_packaging_templates(self):
        pkgbuild = (ROOT / "packaging/arch/PKGBUILD.in").read_text(encoding="utf-8")
        self.assertIn("pkgname=junction-rs\n", pkgbuild)
        self.assertIn('"$pkgdir/usr/bin/junction-rs"', pkgbuild)
        flatpak = (ROOT / "packaging/flatpak/cz.junction_rs.Junction_Rs.yml").read_text(encoding="utf-8")
        self.assertIn("command: junction-rs\n", flatpak)
        # Manifest, build.py, the program and the exported files agree on the ID.
        self.assertEqual(build.APP_ID, "cz.junction_rs.Junction_Rs")
        self.assertIn("\nid: cz.junction_rs.Junction_Rs\n", flatpak)
        main = (ROOT / "src/main.rs").read_text(encoding="utf-8")
        self.assertIn('const APP_ID: &str = "cz.junction_rs.Junction_Rs"', main)
        for source, dest in build.LINUX_DATA:
            self.assertIn(f"install -Dm644 {source} /app/{dest}\n", flatpak)
        self.assertIn("target/release/junction-rs /app/bin/junction-rs", flatpak)
        plist = (ROOT / "packaging/macos/Info.plist.in").read_text(encoding="utf-8")
        self.assertIn("<key>CFBundleName</key><string>Junction Rust</string>", plist)
        self.assertIn(f"<key>CFBundleIdentifier</key><string>{build.MACOS_ID}</string>", plist)
        self.assertIn("<key>CFBundleExecutable</key><string>junction-rs</string>", plist)
        desktop = (ROOT / "data/cz.junction_rs.Junction_Rs.desktop").read_text(encoding="utf-8")
        self.assertIn("\nName=Junction Rust\n", desktop)
        self.assertIn("\nExec=junction-rs %U\n", desktop)


class Android(unittest.TestCase):
    def test_staged_sources(self):
        import tempfile

        with tempfile.TemporaryDirectory() as tmp:
            dest = build.stage_android_sources(Path(tmp) / "src")
            for name in ("Cargo.toml", "Cargo.lock", "src/main.rs", "core/src/lib.rs", "android/rust/src/lib.rs",
                         "android/docker/build-apk.sh", "android/app/build.gradle.kts",
                         "android/app/src/main/AndroidManifest.xml", "data/icons/cz.junction_rs.Junction_Rs.svg"):
                self.assertTrue((dest / name).is_file(), name)
            self.assertFalse((dest / "android" / "rust" / "target").exists())
            self.assertFalse((dest / "target").exists())
            # Staging again replaces the old copy.
            (dest / "stale").write_text("x")
            build.stage_android_sources(dest)
            self.assertFalse((dest / "stale").exists())

    def test_gradle_version(self):
        gradle = (ROOT / "android/app/build.gradle.kts").read_text(encoding="utf-8")
        self.assertIn('applicationId = "cz.junction_rs.Junction_Rs"', gradle)
        self.assertIn('namespace = "cz.junction_rs"', gradle)
        self.assertIn("versionCode = numeric[0] * 10000 + numeric[1] * 100 + numeric[2]", gradle)
        script = (ROOT / "android/docker/build-apk.sh").read_text(encoding="utf-8")
        self.assertIn('/out/junction-rs-$VERSION.apk', script)
        self.assertIn("CoreTest", script)


if __name__ == "__main__":
    unittest.main()
