# Development Guide

## Regenerating Test Fixtures

The test fixtures in `tests/fixtures/` are generated from real profiling data. If you need to regenerate them:

### 1. Compile the sample program

```bash
cd tests/fixtures/sample_project
rustc -g main.rs -o sample_binary
```

The `-g` flag includes debug symbols, which are required for source line mapping.

### 2. Profile with perf

```bash
perf record -F 4000 -o perf.data ./sample_binary
```

- `-F 4000`: Sample at 4000 Hz (default frequency)
- `-o perf.data`: Output file name

### 3. Generate perf script output

```bash
perf script -i perf.data -F ip,sym,srcline 2>/dev/null > ../perf_script_output.txt
```

This text file is used by integration tests so they don't need to run `perf` directly.

### All-in-one command

```bash
cd tests/fixtures/sample_project && \
rustc -g main.rs -o sample_binary && \
perf record -F 4000 -o perf.data ./sample_binary && \
perf script -i perf.data -F ip,sym,srcline 2>/dev/null > ../perf_script_output.txt
```

## Running Tests

```bash
cargo test
```

## Testing the CLI

```bash
# Using the fixture
cargo run -- -p tests/fixtures/sample_project/perf.data -s tests/fixtures/sample_project

# With your own perf.data
cargo run -- -p /path/to/perf.data -s /path/to/source/root
```

## CLI Options

```
-p, --perf-data <PATH>    Path to perf.data file [default: perf.data]
-f, --format <FORMAT>     Output format: terminal, json [default: terminal]
-t, --threshold <FLOAT>   Min percentage to display [default: 0.0]
-s, --source-root <PATH>  Source root for resolving paths
    --freq <HZ>           Sampling frequency [default: 4000]
```

