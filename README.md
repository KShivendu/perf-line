# perf-line

Annotate source code with per-line performance data from Linux perf.

## Usage

```bash
# Record your program
perf record -F 4000 ./your_program

# Annotate source
perf-line -p perf.data -s /path/to/source

# Example run:
perf-line -p tests/fixtures/sample_project/perf.data --list
perf-line -p tests/fixtures/sample_project/perf.data -s tests/fixtures/sample_project -F main.rs -F lib.rs
```

## Example Output

```
=== main.rs ===
Total: 170 samples (42.50 ms)

    6 │     14.25 ms ( 7.64%) │     for i in 0..10_000_000 {
    7 │     20.75 ms (11.13%) │         sum += expensive_add(i);
   22 │      6.75 ms ( 3.62%) │ }
```

<img src="./docs/demo.png"/>

## Install

```bash
cargo install --path .
```

