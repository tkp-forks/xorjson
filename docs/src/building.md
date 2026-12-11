# Building from source

Wheels are published for Linux x86_64 and aarch64 (manylinux), macOS arm64, and
Windows x64, for CPython 3.11 through 3.14 and free-threaded 3.14t. On other
platforms, pip builds xorjson from the source distribution.

Building requires [Rust](https://www.rust-lang.org/) 1.95 or newer and a C
compiler. The Python build backend is [hatchling](https://hatch.pypa.io) with the
[hatch-rs](https://github.com/python-project-templates/hatch-rs) plugin, which pip
installs automatically. Cargo downloads the Rust dependencies during the build, so
it needs network access unless they are already vendored.

```bash
pip install --no-binary xorjson xorjson
```

x86_64 builds other than macOS use AVX-512 at runtime when the CPU supports it.
The `nightly` and `generic_simd` Cargo features from `orjson` need a nightly Rust
toolchain and are not enabled in published wheels.

## Development setup

From a clone of the repository:

```bash
make develop   # install Rust components and the Python develop extras
make build     # build the Rust extension and a wheel
make test      # run the Python test suite
make lint      # run clippy, rustfmt, ruff, and the docs linters
```

`make develop` installs the package in editable mode, so the compiled extension is
written into the `xorjson/` directory. Rebuild with `make build` after changing
Rust code.

The Rust sources are in `rust/`, the Python package and its tests are in
`xorjson/`, and the benchmarks are in `benchmarks/`. The test suite needs only
`pytest`; optional packages such as `numpy`, `pytz`, and `pendulum` enable more
tests, and tests that need a missing package are skipped.

## Release wheels

`make dist` builds wheels for the current platform with
[cibuildwheel](https://cibuildwheel.pypa.io) and a source distribution. CI runs the
same targets on each supported platform.
