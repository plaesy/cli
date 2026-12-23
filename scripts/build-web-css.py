#!/usr/bin/env python3
"""Builds the web client's Tailwind stylesheet: `crates/plaesy/interface/client/assets/tailwind.css`.

Tailwind v4 generates only the classes it finds in scanned files. The scanned set is the client's own
source and the `dioxus-shadcn` crate's source, whose location is machine-specific, so it is read from
`cargo metadata` and never written into the repository. Build output goes under `target/web-css`.

Requires `npm` on PATH. The Tailwind version is pinned below.
"""

import json
import pathlib
import shutil
import subprocess
import sys

TAILWIND = "4.3.5"
ROOT = pathlib.Path(__file__).resolve().parent.parent
CLIENT = ROOT / "crates" / "plaesy" / "interface" / "client"
WORK = ROOT / "target" / "web-css"
NPM = shutil.which("npm") or shutil.which("npm.cmd")


def run(args, cwd):
    subprocess.run(args, cwd=cwd, check=True)


def dioxus_shadcn_src() -> pathlib.Path:
    meta = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--locked", "--all-features"],
        cwd=ROOT,
        check=True,
        capture_output=True,
        text=True,
    )
    for package in json.loads(meta.stdout)["packages"]:
        if package["name"] == "dioxus-shadcn":
            return pathlib.Path(package["manifest_path"]).parent / "src"
    sys.exit("dioxus-shadcn is not in the dependency graph; run cargo fetch first")


def main() -> None:
    if NPM is None:
        sys.exit("npm is required to build the web stylesheet")
    WORK.mkdir(parents=True, exist_ok=True)
    if not (WORK / "node_modules" / "tailwindcss").is_dir():
        run([NPM, "install", "--no-audit", "--no-fund", "--silent",
             f"tailwindcss@{TAILWIND}", f"@tailwindcss/cli@{TAILWIND}"], WORK)

    # Salinan tema dengan `@import "tailwindcss"` penuh diganti ke theme + utilities.
    # File di repo tidak diubah; preflight dari import penuh mengalahkan kelas warna tombol.
    theme_src = (CLIENT / "assets" / "dioxus-shadcn.css").read_text(encoding="utf-8")
    assert theme_src.startswith('@import "tailwindcss";'), "dioxus-shadcn.css import changed"
    theme_src = ('@import "tailwindcss/theme.css" layer(theme);\n'
                 '@import "tailwindcss/utilities.css" layer(utilities);\n' + theme_src[len('@import "tailwindcss";'):])
    (WORK / "dioxus-shadcn.css").write_text(theme_src, encoding="utf-8")
    shadcn = dioxus_shadcn_src().as_posix()
    client_src = (CLIENT / "src").as_posix()
    (WORK / "input.css").write_text(
        "\n".join([
            # Urutan layer: legacy paling rendah, lalu utilitas menang atas aturan lama (lihat `layered`
            # di platform/web/mod.rs). Harus baris pertama, sebelum import apa pun.
            '@layer legacy, theme, base, components, utilities;',
            # Tanpa preflight: base `button{color:inherit}` mengalahkan kelas warna tombol
            # (text-primary-foreground). Hanya theme dan utilities yang diimpor.
            '@import "tailwindcss/theme.css" layer(theme);',
            '@import "tailwindcss/utilities.css" layer(utilities);',
            '@import "./dioxus-shadcn.css";',
            f'@source "{client_src}";',
            f'@source "{shadcn}";',
            "",
        ]),
        encoding="utf-8",
    )
    bins = [WORK / "node_modules" / ".bin" / "tailwindcss.cmd", WORK / "node_modules" / ".bin" / "tailwindcss"]
    local_bin = next((b for b in bins if b.exists()), None)
    cmd = [str(local_bin)] if local_bin else [NPM, "exec", "--", "tailwindcss"]
    run(cmd + ["-i", "input.css", "-o", str((CLIENT / "assets" / "tailwind.css").resolve()), "--minify"], WORK)
    print("wrote", CLIENT / "assets" / "tailwind.css")


if __name__ == "__main__":
    main()
