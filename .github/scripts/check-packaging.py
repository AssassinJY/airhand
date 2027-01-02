"""Run with Python 3 + PyYAML. Never start Airhand, install a package or signal a process."""

import json
import os
from pathlib import Path
import plistlib
import re
import shutil
import subprocess
import tempfile
import unittest

import yaml


ROOT = Path(__file__).resolve().parents[2]
APP_ID = "app.airhand.desktop"
MACOS_ID = "app.airhand.client"  # Required by the installed 0.5 updater.


def prepare_build(root, platform):
    shutil.copytree(ROOT / "packaging" / platform, root / "packaging" / platform)
    shutil.copytree(ROOT / "assets", root / "assets")
    shutil.copy(ROOT / "LICENSE", root)
    (root / "desktop").mkdir()
    (root / "desktop/Cargo.toml").write_text('[package]\nversion.workspace = true\n[workspace.package]\nversion = "1.2.3-rc.4"\n')


def fake_executable(path, body):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("#!/bin/bash\nset -eu\n" + body + "\n")
    path.chmod(0o755)


class Packaging(unittest.TestCase):
    def test_compose_preserves_service_data_mounts(self):
        for directory, name, variable in [
            (ROOT, "airhand", "AIRHAND_RELAY_DATA_DIR"),
            (ROOT / "web", "airhand-web", "AIRHAND_WEB_DATA_DIR"),
        ]:
            with self.subTest(service=name):
                compose = yaml.safe_load((directory / "docker-compose.yml").read_bytes())
                service = compose["services"][name]
                self.assertIn("./data:/data", service["volumes"])
                self.assertNotIn(variable, service.get("environment", {}))
                dockerfile = ROOT / service["build"]["dockerfile"]
                self.assertIn(f"{variable}=/data", dockerfile.read_text(encoding="utf-8").split())

    def test_workflow_and_shell_syntax(self):
        for path in (ROOT / ".github/workflows").glob("*.yml"):
            workflow = yaml.safe_load(path.read_text(encoding="utf-8"))
            for job in workflow["jobs"].values():
                for step in job["steps"]:
                    if "run" in step:
                        script = re.sub(r"\$\{\{.*?\}\}", "value", step["run"])
                        subprocess.run(["bash", "-n"], input=script.encode(), check=True)
        for path in ["packaging/linux/build.sh", "packaging/linux/airhand-headless.sh",
                     "packaging/macos/build.sh", "tools/linux-test.sh",
                     *(ROOT / ".github/scripts").glob("*.sh")]:
            subprocess.run(["bash", "-n", path], cwd=ROOT, check=True)
        subprocess.run(["sh", "-n", "packaging/linux/prerm"], cwd=ROOT, check=True)

    def test_candidate_desktop_jobs_do_not_depend_on_android_credentials(self):
        jobs = yaml.safe_load((ROOT / ".github/workflows/release.yml").read_bytes())["jobs"]
        update_check, = [step for step in jobs["prepare"]["steps"]
                         if step.get("name") == "Check update signing configuration"]
        android_check, = [step for step in jobs["android"]["steps"]
                          if step.get("name") == "Check Android signing configuration"]
        for mask in range(32):
            public, private, store, alias, password = [bool(mask & (1 << n)) for n in range(5)]
            env = {"AIRHAND_UPDATE_PUBLIC_KEY": "public" if public else "",
                   "HAS_UPDATE_PRIVATE_KEY": str(private).lower(), "HAS_KEYSTORE": str(store).lower(),
                   "HAS_ALIAS": str(alias).lower(), "HAS_PASSWORD": str(password).lower()}
            with self.subTest(env=env):
                for step, valid in [(update_check, public == private), (android_check, store and alias and password)]:
                    result = subprocess.run(["bash", "-eu", "-c", step["run"]],
                                            env=env, stdout=subprocess.DEVNULL)
                    self.assertEqual(result.returncode, 0 if valid else 1)
        self.assertIn("android", jobs["release"]["needs"])

    def test_release_requires_explicit_stable_publication(self):
        jobs = yaml.safe_load((ROOT / ".github/workflows/release.yml").read_bytes())["jobs"]
        release = jobs["release"]
        self.assertEqual(
            release["if"], "github.event_name == 'push' || inputs.mode == 'publish-stable'",
        )
        publish, = [step for step in release["steps"]
                    if step.get("name") == "Upload assets and publish only on explicit request"]
        scenarios = [
            ("", "missing", 0, ["view", "create", "upload"]),
            ("", "true", 0, ["view", "upload"]),
            ("publish-stable", "true", 0, ["view", "upload", "edit"]),
            ("publish-stable", "false", 1, ["view"]),
        ]
        for mode, state, status, operations in scenarios:
            with self.subTest(mode=mode, state=state), tempfile.TemporaryDirectory() as temp:
                fake_executable(Path(temp) / "gh", """
printf '%s\n' "$2" >> operations
if [[ $2 == view ]]; then
    [[ $STATE != missing ]] || exit 1
    printf '%s\n' "$STATE"
fi""")
                env = {"PATH": f"{temp}:/usr/bin:/bin", "MODE": mode, "STATE": state, "TAG": "v0.6.0-sun.24"}
                result = subprocess.run(["bash", "-eu", "-c", publish["run"]], cwd=temp, env=env,
                                        stdout=subprocess.DEVNULL)
                self.assertEqual(result.returncode, status)
                self.assertEqual((Path(temp) / "operations").read_text().splitlines(), operations)

    def test_fork_release_artifacts_match_update_asset_names(self):
        jobs = yaml.safe_load((ROOT / ".github/workflows/release.yml").read_bytes())["jobs"]
        version = "0.6.0-sun.24"
        assets = set()
        for platform in ("windows", "macos", "android"):
            upload, = [step for step in jobs[platform]["steps"]
                       if step.get("uses", "").startswith("actions/upload-artifact@")]
            assets.add(upload["with"]["path"].replace("${{ env.VERSION }}", version))
        fixture = json.loads((ROOT / ".github/scripts/test-update.json").read_bytes())
        payload = json.loads(fixture["payload"])
        fork_targets = ("windows-x64-setup.exe", "macos-arm64.dmg", "android.apk")
        matches = {f"dist/Airhand_{version}_{target}" for target in fork_targets
                   if f"Airhand_{payload['version']}_{target}" in payload["assets"]}
        self.assertEqual(len(matches), 3)
        self.assertEqual(assets, matches)

    def test_macos_identity_and_permissions(self):
        info = plistlib.loads((ROOT / "packaging/macos/Info.plist").read_bytes())
        self.assertEqual(info["CFBundleIdentifier"], MACOS_ID)
        signer = (ROOT / ".github/scripts/sign-macos.sh").read_text().splitlines()
        self.assertIn(f"bundle_id={MACOS_ID}", signer)
        self.assertIn("identity=44293758c02555088674f74aa46d54db85a28a58", signer)
        self.assertEqual(info["CFBundleExecutable"], "airhand")
        self.assertTrue((ROOT / "assets/icons" / info["CFBundleIconFile"]).is_file())
        for key in ["ScreenCapture", "AudioCapture", "Microphone", "Camera", "AppleEvents"]:
            self.assertTrue(info[f"NS{key}UsageDescription"])
        rights = plistlib.loads((ROOT / "packaging/macos/Entitlements.plist").read_bytes())
        for key in ["device.audio-input", "device.camera", "automation.apple-events"]:
            self.assertTrue(rights[f"com.apple.security.{key}"])

    def test_macos_dmg_layout_and_bundle_signing(self):
        # Stub Apple tools and capture the DMG source tree, not a real disk image.
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            prepare_build(root, "macos")
            target = "aarch64-apple-darwin"
            release = Path("target") / target / "release"
            fake_executable(root / "desktop" / release / "airhand", "exit 99")
            tools = root / "tools"
            fake_executable(tools / "lipo", '[[ $1 == -archs && -f $2 ]]; echo arm64')
            fake_executable(tools / "plutil", ":")
            fake_executable(tools / "codesign", '[[ -e ${!#} ]]; echo "$*" >> signatures')
            fake_executable(tools / "hdiutil", """
case "$1" in
    create) [[ $4 == -srcfolder ]]; cp -RP "$5" "Airhand Volume"; : > "${!#}" ;;
    verify) [[ -f $2 ]] ;;
    *) exit 1 ;;
esac""")
            env = {"PATH": f"{tools}:/usr/bin:/bin"}
            subprocess.run(["bash", "packaging/macos/build.sh", target], cwd=root, env=env, check=True)
            volume = root / "Airhand Volume"
            self.assertEqual({p.name for p in volume.iterdir()}, {"Airhand.app", "Applications"})
            binaries = volume / "Airhand.app/Contents/MacOS"
            self.assertEqual({p.name for p in binaries.iterdir()}, {"airhand"})
            self.assertTrue(os.access(binaries / "airhand", os.X_OK))
            self.assertEqual(os.readlink(volume / "Applications"), "/Applications")
            self.assertTrue((root / "dist/Airhand_1.2.3-rc.4_macos-arm64.dmg").is_file())
            signatures = (root / "signatures").read_text()
            self.assertRegex(signatures, r"--sign - --options runtime --entitlements "
                                         r"packaging/macos/Entitlements\.plist \S+/volume/Airhand\.app")
            self.assertRegex(signatures, r"--verify --strict .*?/volume/Airhand\.app")

    def test_desktop_identity_and_command(self):
        setup = (ROOT / "packaging/windows/installer.nsi").read_text(encoding="utf-8")
        self.assertIn(f'!define APPID "{APP_ID}"', setup.splitlines())
        desktop = (ROOT / "packaging/linux/airhand.desktop").read_text(encoding="utf-8")
        self.assertIn(f"StartupWMClass={APP_ID}", desktop.splitlines())
        self.assertIn("Exec=/usr/bin/airhand", desktop.splitlines())

    def test_application_id_tree(self):
        paths = (ROOT / "crates/airhand-paths/src/lib.rs").read_text(encoding="utf-8")
        self.assertIn(f'#[cfg(target_os = "macos")]\npub const DESKTOP_ID: &str = "{MACOS_ID}";', paths)
        self.assertIn(f'#[cfg(not(target_os = "macos"))]\npub const DESKTOP_ID: &str = "{APP_ID}";', paths)
        self.assertIn('pub const AWDL_ID: &str = "app.airhand.awdl";', paths)
        helper = (ROOT / "desktop/host/src/awdl/helper.rs").read_text(encoding="utf-8")
        self.assertIn('"/Library/LaunchDaemons/app.airhand.awdl.plist"', helper)
        self.assertIn('"/Library/PrivilegedHelperTools/app.airhand.awdl"', helper)
        android = (ROOT / "android/app/build.gradle.kts").read_text(encoding="utf-8")
        for field in ("applicationId", "namespace"):
            self.assertIn(f'{field} = "app.airhand.android"', android)
        ios = yaml.safe_load((ROOT / "ios/project.yml").read_text(encoding="utf-8"))
        self.assertEqual(ios["options"]["bundleIdPrefix"], "app.airhand")
        for target, suffix in (("Airhand", "ios"), ("AirhandBroadcast", "ios.broadcast")):
            bundle = ios["targets"][target]["settings"]["base"]["PRODUCT_BUNDLE_IDENTIFIER"]
            self.assertEqual(bundle, f"app.airhand.{suffix}")

    def test_removal_only_targets_the_packaged_binary(self):
        # Simulate the executable check and replace the sole external command with a shell builtin.
        script = (ROOT / "packaging/linux/prerm").read_text(encoding="utf-8")
        script = script.replace("start-stop-daemon", r"printf '%s\n'")
        for action in ["upgrade", "failed-upgrade", "deconfigure", "remove"]:
            for exists in [False, True]:
                probe = "/bin/sh" if exists else "/nonexistent/airhand"
                mock = script.replace("-x /usr/bin/airhand", f"-x {probe}")
                output = subprocess.check_output(["sh", "-c", "PATH=/nonexistent\n" + mock, "prerm", action], text=True)
                expected = ["--stop", "--oknodo", "--retry=TERM/10/KILL/2", "--exec", "/usr/bin/airhand"]
                self.assertEqual(output.splitlines(), expected if action == "remove" and exists else [])

    @unittest.skipUnless(shutil.which("dpkg-gencontrol"), "needs Debian build tools")
    def test_deb_layout_and_upgrade_order(self):
        # Package an inert fixture, not a desktop build. Extract it without ever asking dpkg to install it.
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            prepare_build(root, "linux")
            (root / "desktop/target/release").mkdir(parents=True)
            shutil.copy("/bin/true", root / "desktop/target/release/airhand")
            subprocess.run(["bash", "packaging/linux/build.sh"], cwd=root, check=True)
            native = subprocess.check_output(["dpkg", "--print-architecture"], text=True).strip()
            arch = {"amd64": "x64", "arm64": "arm64"}[native]
            deb = root / f"dist/Airhand_1.2.3-rc.4_linux-{arch}.deb"
            def field(key):
                return subprocess.check_output(["dpkg-deb", "-f", deb, key], text=True).strip()

            self.assertEqual(field("Package"), "airhand")
            self.assertEqual(field("Architecture"), native)
            self.assertEqual(field("Version"), "1.2.3~rc.4")
            subprocess.run(["dpkg", "--compare-versions", field("Version"), "lt", "1.2.3"], check=True)
            self.assertIn("libc6", field("Depends"))  # from /bin/true, not the hand-written control
            extracted = root / "unpacked"
            subprocess.run(["dpkg-deb", "--raw-extract", deb, extracted], check=True)
            self.assertEqual({p.name for p in (extracted / "usr/bin").iterdir()}, {"airhand", "airhand-headless"})
            self.assertEqual({p.name for p in (extracted / "DEBIAN").iterdir()}, {"control", "prerm"})
            for name in ["usr/bin/airhand", "usr/bin/airhand-headless", "DEBIAN/prerm"]:
                self.assertTrue(os.access(extracted / name, os.X_OK))
            self.assertEqual((extracted / "usr/bin/airhand").read_bytes(), Path("/bin/true").read_bytes())
            for name in [f"applications/{APP_ID}.desktop", "icons/hicolor/128x128/apps/airhand.png",
                         "doc/airhand/copyright", "doc/airhand/libaom.txt"]:
                self.assertTrue((extracted / "usr/share" / name).is_file())


if __name__ == "__main__":
    unittest.main()
