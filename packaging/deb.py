"""Build the native Debian package. Python is used only at build time."""
import json
import shutil
import subprocess
import tempfile
from pathlib import Path

APP = "io.github.marvibiene.ImageShare"


def output(*args):
    return subprocess.check_output(args, text=True).strip()


def build():
    subprocess.run(["cargo", "build", "--release", "--locked"], check=True)
    host = output("rustc", "-vV").split("host: ")[1].splitlines()[0]
    meta = json.loads(output("cargo", "metadata", "--locked", "--format-version",
                             "1", "--filter-platform", host))
    target = Path(meta["target_directory"])
    project = next(p for p in meta["packages"] if p["id"] == meta["resolve"]["root"])
    version = project["version"]
    arch = output("dpkg", "--print-architecture")
    dist = Path("dist")
    dist.mkdir(exist_ok=True)
    package = dist / f"image-share_{version}_{arch}.deb"
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        root.chmod(0o755)
        for src, dst in [
            (target / "release/image-share", "usr/bin/image-share"),
            (f"packaging/{APP}.desktop", f"usr/share/applications/{APP}.desktop"),
            (f"packaging/{APP}.svg", f"usr/share/icons/hicolor/scalable/apps/{APP}.svg"),
            ("LICENSE", "usr/share/doc/image-share/copyright"),
            ("README.md", "usr/share/doc/image-share/README.md"),
        ]:
            file = root / dst
            file.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(src, file)
            file.chmod(0o755 if dst.startswith("usr/bin/") else 0o644)
        notices = root / "usr/share/doc/image-share/THIRD-PARTY"
        with notices.open("wb") as stream:
            for dep in sorted(meta["packages"], key=lambda p: p["id"]):
                if not dep["source"]:
                    continue
                folder = Path(dep["manifest_path"]).parent
                files = sorted(f for f in folder.iterdir() if f.is_file() and
                               f.name.startswith(("LICENSE", "COPYRIGHT", "NOTICE")))
                if not files:
                    raise RuntimeError(f"License missing for {dep['id']}")
                for f in files:
                    stream.write(f"\n{dep['name']} {dep['version']} - {f.name}\n".encode())
                    stream.write(f.read_bytes() + b"\n")
        control = root / "DEBIAN/control"
        control.parent.mkdir()
        control.write_text(f"""Package: image-share
Version: {version}
Architecture: {arch}
Section: graphics
Priority: optional
Maintainer: Image Share contributors <noreply@users.noreply.github.com>
Homepage: https://github.com/MarviBiene/image-share
Depends: kde-spectacle (>= 4:6.3), openssh-client, ksshaskpass, libgtk-4-1 (>= 4.12), libglib2.0-0t64, libgdk-pixbuf-2.0-0, webp-pixbuf-loader, libpango-1.0-0, libcairo2, libc6 (>= 2.38), libgcc-s1
Description: Capture, edit and share screenshots on KDE Plasma
 Save PNG files locally and draw on them or redact sensitive details.
 Optionally upload over SFTP and copy the HTTPS link to the clipboard.
""")
        subprocess.run(["dpkg-deb", "--root-owner-group", "--build", tmp, package], check=True)


if __name__ == "__main__":
    build()
