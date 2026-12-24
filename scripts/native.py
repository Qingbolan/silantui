"""Build a relocatable native SDK from the same locked workspace as the wheel."""

from pathlib import Path
import re
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
NATIVE = ROOT / "native"


def build():
    command = [
        "cargo",
        "rustc",
        # CI can force colors even when stdout is piped into the CMake generator.
        "--color",
        "never",
        "--locked",
        "--release",
        "-p",
        "silantui-ffi",
        "--",
        "--print",
        "native-static-libs",
    ]
    if sys.platform == "darwin":
        command.extend(
            ["-C", "link-arg=-Wl,-install_name,@rpath/libsilantui_native.dylib"]
        )
    result = subprocess.run(
        command, cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True
    )
    print(result.stdout)
    result.check_returncode()
    # Keep rustc's system library order, including Apple framework pairs.
    match = re.search(r"native-static-libs: (.+)", result.stdout)
    if not match or not match[1].isprintable():
        raise RuntimeError("Expected a plain-text native-static-libs list from rustc")
    return link_settings(match[1])


def link_settings(value):
    # MSVC interprets /DEFAULTLIB as a linker option. In the library list
    # CMake would turn it into a path and append an object file extension.
    libraries, options = [], []
    for item in re.findall(r"-framework \S+|\S+", value):
        if item.lower().startswith("/defaultlib:"):
            options.append(item)
        else:
            libraries.append(item)
    return ";".join(libraries), ";".join(options)


def package(prefix):
    libs, options = build()
    shared, static = {
        "darwin": ("lib/libsilantui_native.dylib", "lib/libsilantui_native.a"),
        "linux": ("lib/libsilantui_native.so", "lib/libsilantui_native.a"),
        "win32": ("bin/silantui_native.dll", "lib/silantui_native.lib"),
    }[sys.platform]
    files = [shared, static]
    if sys.platform == "win32":
        files.append("lib/silantui_native.dll.lib")
    for path in files:
        (prefix / path).parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(ROOT / "target/release" / Path(path).name, prefix / path)
    shutil.copytree(NATIVE / "include", prefix / "include", dirs_exist_ok=True)
    shutil.copy2(ROOT / "LICENSE", prefix)
    config = prefix / "lib/cmake/SilanTUI"
    config.mkdir(parents=True, exist_ok=True)
    template = (NATIVE / "SilanTUIConfig.cmake.in").read_text()
    (config / "SilanTUIConfig.cmake").write_text(
        template.replace("@SHARED@", shared)
        .replace("@STATIC@", static)
        .replace("@LIBS@", libs)
        .replace("@OPTIONS@", options)
    )
    version = re.search(r'(?m)^version = "([^"]+)"', (ROOT / "Cargo.toml").read_text())[
        1
    ]
    subprocess.run(
        ["cmake", f"-DVERSION={version}", "-P", NATIVE / "version.cmake"],
        cwd=config,
        check=True,
    )


if __name__ == "__main__":
    package(Path(sys.argv[1]).resolve())
