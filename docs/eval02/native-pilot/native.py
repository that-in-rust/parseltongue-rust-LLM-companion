"""Shared offline execution environment for the macOS relative pilot."""

import json
import os
import signal
import subprocess
import time
from pathlib import Path

CLT = Path("/Library/Developer/CommandLineTools")
CHAIN = Path(
    subprocess.check_output(["rustup", "which", "cargo"], text=True).strip()
).parent.parent
REGISTRY = Path.home() / ".cargo/registry"
CBM = (Path.home() / ".local/bin/codebase-memory-mcp").resolve()
TESTS = {
    "async": ["-p", "async-trait", "--test", "test"],
    "bincode": ["-p", "bincode", "--test", "test"],
    "tracing": ["-p", "tracing-subscriber@0.2.24", "--test", "layer_filters"],
    "bytes": ["-p", "bytes", "--tests"],
    "chrono": ["-p", "chrono", "--lib"],
    "clap": ["-p", "clap@3.0.0-beta.2", "--test", "help", "--test", "possible_values"],
}


def run_box(argv, source, state, *, target=None, product=None, seconds=180):
    """No shell, TCP or access to other attempts. Only the sandbox owns writes."""
    source = Path(source).resolve()
    state = Path(state).resolve()
    target = Path(target or state / "target").resolve()
    locations = {
        "HOME": state / "home",
        "TMPDIR": state / "tmp",
        "XDG_CONFIG_HOME": state / "config",
        "XDG_CACHE_HOME": state / "cache",
        "XDG_DATA_HOME": state / "data",
        "CARGO_HOME": state / "cargo",
        "CBM_CACHE_DIR": state / "cb",
        "CBM_RUNTIME_DIR": state / "u",
        "CARGO_TARGET_DIR": target,
    }
    for directory in locations.values():
        directory.mkdir(exist_ok=True, parents=True)
    reg = locations["CARGO_HOME"] / "registry"
    reg.mkdir(exist_ok=True)
    for sub in ("src", "index", "cache"):
        if not (reg / sub).is_symlink():
            (reg / sub).symlink_to(REGISTRY / sub, target_is_directory=True)
    env = {k: str(v) for k, v in locations.items()}
    env.update(
        PATH=f"{CHAIN}/bin:{CLT}/usr/bin:/usr/bin:/bin",
        TZ="UTC",
        SDKROOT=str(CLT / "SDKs/MacOSX.sdk"),
        LANG="C",
        LC_ALL="C",
        CARGO_NET_OFFLINE="true",
        CARGO_BUILD_JOBS="2",
        CARGO_INCREMENTAL="0",
        CARGO_PROFILE_TEST_DEBUG="0",
        CARGO_PROFILE_DEV_DEBUG="0",
        RUSTFLAGS="--cap-lints allow",
        RUSTC=str(CHAIN / "bin/rustc"),
        CBM_ALLOWED_ROOT=str(source),
        CBM_LSP_DISABLED="1",
        CBM_WORKERS="2",
        PARSELTongue_CBM_BIN=str(CBM),
        PARSELTONGUE_SOP="full",
    )
    system = [
        Path(x)
        for x in [
            "/System",
            "/usr/lib",
            "/usr/bin",
            "/bin",
            "/usr/share",
            "/private/etc/ssl",
            "/private/etc/localtime",
            "/private/var/db/timezone",
            "/dev",
            "/Library/Apple",
        ]
    ]
    readable = [*system, CLT, CHAIN, REGISTRY, CBM, source, state, target]
    if product:
        readable.append(Path(product).resolve())
        if Path(product).name in ("ggrep", "grep"):
            readable.append(Path("/opt/homebrew/opt/pcre2").resolve())

    def rules(paths, mode):
        return " ".join(f"({mode} {json.dumps(str(p))})" for p in paths)

    parents = {p for root in readable for p in root.parents}
    profile = (
        "(version 1)(deny default)(allow sysctl-read)(allow process*)"
        '(allow mach-lookup (global-name "com.apple.system.logger"))'
        "(allow file-read-metadata)"
        + "(allow file-read-data "
        + rules(parents, "literal")
        + ")"
        "(allow file-read* " + rules(readable, "subpath") + ")"
        "(allow file-map-executable " + rules(readable, "subpath") + ")"
        "(allow file-write* "
        + rules([source, state, target], "subpath")
        + ' (literal "/dev/null"))'
        "(allow network* " + rules([state / "u"], "subpath") + ")"
    )
    if Path(argv[0]).resolve() == CBM or (
        product and Path(product).name == "parseltongue"
    ):
        profile += '(allow file-read* file-write* (regex #"^/private/tmp/cbm-search-[A-Za-z0-9]+(/.*)?$"))'
    if product and Path(product).name == "parseltongue":
        # rust-analyzer drops its proc-macro helper by signalling and reaping its own child.
        profile += "(allow signal (target children))"
    start = time.monotonic()
    with subprocess.Popen(
        ["/usr/bin/sandbox-exec", "-p", profile, *map(str, argv)],
        cwd=source,
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        start_new_session=True,
    ) as proc:
        try:
            out, err = proc.communicate(timeout=seconds)
        except subprocess.TimeoutExpired:
            os.killpg(proc.pid, signal.SIGKILL)
            out, err = proc.communicate()
            return (
                124,
                out.decode(errors="replace"),
                err.decode(errors="replace"),
                time.monotonic() - start,
            )
    return (
        proc.returncode,
        out.decode(errors="replace"),
        err.decode(errors="replace"),
        time.monotonic() - start,
    )
