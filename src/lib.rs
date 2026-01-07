//! Core library for parsing perf profiling data and annotating source code.
//!
//! This module provides functions to:
//! - Parse `perf report` output to extract source locations with sample counts
//! - Convert sample counts to estimated time based on sampling frequency
//! - Annotate source files with per-line performance data
//!
//! Uses `perf report --sort srcline` for fast, pre-aggregated results.

use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::Path;
use std::process::Command;

/// A single source location with associated sample count
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceLocation {
    pub file: String,
    pub line: usize,
    pub samples: u64,
}

/// Aggregated performance data for a source line
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LinePerf {
    pub line_num: usize,
    pub samples: u64,
    pub percentage: f64,
    /// Estimated time in nanoseconds (based on sampling frequency)
    pub time_ns: u64,
}

/// Performance data for an entire file
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FilePerf {
    pub path: String,
    pub lines: HashMap<usize, LinePerf>,
    pub total_samples: u64,
    pub total_time_ns: u64,
}

/// Annotated line with source content and performance data
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnnotatedLine {
    pub line_num: usize,
    pub content: String,
    pub samples: u64,
    pub percentage: f64,
    pub time_ns: u64,
}

/// Full annotation for a source file
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileAnnotation {
    pub path: String,
    pub lines: Vec<AnnotatedLine>,
    pub total_samples: u64,
    pub total_time_ns: u64,
}

/// Configuration for parsing and annotation
#[derive(Debug, Clone)]
pub struct PerfConfig {
    /// Sampling frequency in Hz (samples per second)
    /// Default perf record uses 4000 Hz
    pub sample_freq_hz: u64,
    /// Minimum percentage threshold to include a line
    pub threshold_percent: f64,
    /// Source root directory for resolving relative paths
    pub source_root: Option<String>,
}

impl Default for PerfConfig {
    fn default() -> Self {
        Self {
            sample_freq_hz: 4000, // Default perf record frequency
            threshold_percent: 0.0,
            source_root: None,
        }
    }
}

/// Parse perf report output text and extract source locations with sample counts.
///
/// The input should be the output of `perf report --stdio --sort srcline --show-nr-samples`.
/// Each line contains pre-aggregated percentage, sample count, and source location.
///
/// # Example
/// ```
/// use perf_line::parse_perf_report_output;
///
/// let output = r#"
/// # Overhead  Samples  Source:Line
///    10.73%       33  /path/to/file.rs:42
///     7.33%       23  /path/to/file.rs:100
/// "#;
///
/// let locations = parse_perf_report_output(output);
/// assert_eq!(locations.len(), 2);
/// ```
pub fn parse_perf_report_output(output: &str) -> Vec<SourceLocation> {
    let mut locations = Vec::new();

    // Regex to match perf report lines like:
    //    10.73%       33  /path/to/file.rs:42
    // Captures: percentage (unused), sample count, file path, line number
    let re = Regex::new(
        r"^\s+[\d.]+%\s+(\d+)\s+(.+\.(rs|c|cpp|cc|h|hpp|go|py|java|js|ts)):(\d+)\s*$",
    )
    .expect("Invalid regex");

    for line in output.lines() {
        if let Some(caps) = re.captures(line) {
            let samples: u64 = caps.get(1).unwrap().as_str().parse().unwrap_or(0);
            let file = caps.get(2).unwrap().as_str().to_string();
            let line_num: usize = caps.get(4).unwrap().as_str().parse().unwrap_or(0);

            if line_num > 0 && samples > 0 {
                locations.push(SourceLocation {
                    file,
                    line: line_num,
                    samples,
                });
            }
        }
    }

    locations
}

/// Parse perf script output text and extract source locations with sample counts.
///
/// **Deprecated**: Use `parse_perf_report_output` for better performance.
///
/// The input should be the output of `perf script -F ip,sym,srcline`.
/// Each line containing a source file:line reference is counted as one sample.
///
/// # Example
/// ```
/// use perf_line::parse_perf_script_output;
///
/// let output = r#"
///     7fff12345678 main+0x10 /path/to/file.rs:42
///     7fff12345678 main+0x10 /path/to/file.rs:42
///     7fff12345678 foo+0x20 /path/to/file.rs:100
/// "#;
///
/// let locations = parse_perf_script_output(output);
/// assert_eq!(locations.len(), 2); // 2 unique locations
/// ```
#[deprecated(since = "0.2.0", note = "Use parse_perf_report_output for better performance")]
pub fn parse_perf_script_output(output: &str) -> Vec<SourceLocation> {
    let mut location_counts: HashMap<(String, usize), u64> = HashMap::new();

    // Regex to match source locations like: /path/to/file.rs:123
    // Supports common source extensions: rs, c, cpp, cc, h, hpp, go, py, java, js, ts
    let re = Regex::new(r"([^:\s]+\.(rs|c|cpp|cc|h|hpp|go|py|java|js|ts)):(\d+)")
        .expect("Invalid regex");

    for line in output.lines() {
        if let Some(caps) = re.captures(line) {
            let file = caps.get(1).unwrap().as_str().to_string();
            let line_num: usize = caps.get(3).unwrap().as_str().parse().unwrap_or(0);

            if line_num > 0 {
                *location_counts.entry((file, line_num)).or_insert(0) += 1;
            }
        }
    }

    location_counts
        .into_iter()
        .map(|((file, line), samples)| SourceLocation {
            file,
            line,
            samples,
        })
        .collect()
}

/// Run `perf report` on a perf.data file and parse the output.
///
/// Uses `perf report --sort srcline` which is ~34x faster than `perf script`
/// for large profiles because it returns pre-aggregated results.
pub fn parse_perf_data(perf_data_path: &Path) -> io::Result<Vec<SourceLocation>> {
    let output = Command::new("perf")
        .args([
            "report",
            "--stdio",
            "--sort",
            "srcline",
            "--no-children",
            "-g",
            "none",
            "--full-source-path",
            "--show-nr-samples",
            "-i",
            perf_data_path.to_str().unwrap_or("perf.data"),
        ])
        .output()?;

    if !output.status.success() {
        return Err(io::Error::new(
            io::ErrorKind::Other,
            format!(
                "perf report failed: {}",
                String::from_utf8_lossy(&output.stderr)
            ),
        ));
    }

    let report_output = String::from_utf8_lossy(&output.stdout);
    Ok(parse_perf_report_output(&report_output))
}

/// Convert sample count to time in nanoseconds based on sampling frequency.
///
/// # Arguments
/// * `samples` - Number of samples recorded
/// * `freq_hz` - Sampling frequency in Hz (samples per second)
///
/// # Returns
/// Estimated time in nanoseconds
pub fn samples_to_time_ns(samples: u64, freq_hz: u64) -> u64 {
    if freq_hz == 0 {
        return 0;
    }
    // time_seconds = samples / freq_hz
    // time_ns = time_seconds * 1e9 = samples * 1e9 / freq_hz
    (samples as u128 * 1_000_000_000 / freq_hz as u128) as u64
}

/// Format time in nanoseconds to a human-readable string.
///
/// # Example
/// ```
/// use perf_line::format_time_ns;
///
/// assert_eq!(format_time_ns(1_500_000_000), "1.50 s");
/// assert_eq!(format_time_ns(684_000_000), "684.00 ms");
/// assert_eq!(format_time_ns(4_000_000), "4.00 ms");
/// assert_eq!(format_time_ns(1_500_000), "1.50 ms");
/// assert_eq!(format_time_ns(500_000), "500.00 µs");
/// assert_eq!(format_time_ns(500), "500 ns");
/// ```
pub fn format_time_ns(ns: u64) -> String {
    if ns == 0 {
        return String::new();
    }

    if ns >= 1_000_000_000 {
        // >= 1 second
        format!("{:.2} s", ns as f64 / 1_000_000_000.0)
    } else if ns >= 1_000_000 {
        // >= 1 millisecond
        format!("{:.2} ms", ns as f64 / 1_000_000.0)
    } else if ns >= 1_000 {
        // >= 1 microsecond
        format!("{:.2} µs", ns as f64 / 1_000.0)
    } else {
        format!("{} ns", ns)
    }
}

/// Aggregate source locations into per-file performance data.
///
/// Groups samples by file and line, calculates percentages and estimated times.
pub fn aggregate_by_file(
    locations: &[SourceLocation],
    config: &PerfConfig,
) -> HashMap<String, FilePerf> {
    let total_samples: u64 = locations.iter().map(|l| l.samples).sum();

    let mut file_map: HashMap<String, HashMap<usize, u64>> = HashMap::new();

    for loc in locations {
        file_map
            .entry(loc.file.clone())
            .or_default()
            .entry(loc.line)
            .and_modify(|s| *s += loc.samples)
            .or_insert(loc.samples);
    }

    file_map
        .into_iter()
        .map(|(path, line_samples)| {
            let file_total: u64 = line_samples.values().sum();

            let lines: HashMap<usize, LinePerf> = line_samples
                .into_iter()
                .map(|(line_num, samples)| {
                    let percentage = if total_samples > 0 {
                        (samples as f64 / total_samples as f64) * 100.0
                    } else {
                        0.0
                    };
                    let time_ns = samples_to_time_ns(samples, config.sample_freq_hz);

                    (
                        line_num,
                        LinePerf {
                            line_num,
                            samples,
                            percentage,
                            time_ns,
                        },
                    )
                })
                .collect();

            (
                path.clone(),
                FilePerf {
                    path,
                    lines,
                    total_samples: file_total,
                    total_time_ns: samples_to_time_ns(file_total, config.sample_freq_hz),
                },
            )
        })
        .collect()
}

/// Annotate a source file with performance data.
///
/// Reads the source file and combines each line with its performance data.
pub fn annotate_file(
    source_path: &Path,
    file_perf: &FilePerf,
    _total_samples: u64,
    config: &PerfConfig,
) -> io::Result<FileAnnotation> {
    let content = fs::read_to_string(source_path)?;
    let source_lines: Vec<&str> = content.lines().collect();

    let mut annotated_lines = Vec::with_capacity(source_lines.len());

    for (idx, line_content) in source_lines.iter().enumerate() {
        let line_num = idx + 1;
        let line_perf = file_perf.lines.get(&line_num);

        let (samples, percentage, time_ns) = if let Some(perf) = line_perf {
            (perf.samples, perf.percentage, perf.time_ns)
        } else {
            (0, 0.0, 0)
        };

        // Apply threshold filter
        if percentage >= config.threshold_percent || config.threshold_percent == 0.0 {
            annotated_lines.push(AnnotatedLine {
                line_num,
                content: line_content.to_string(),
                samples,
                percentage,
                time_ns,
            });
        }
    }

    Ok(FileAnnotation {
        path: file_perf.path.clone(),
        lines: annotated_lines,
        total_samples: file_perf.total_samples,
        total_time_ns: file_perf.total_time_ns,
    })
}

/// Resolve source file path, optionally using a source root.
pub fn resolve_source_path(file_path: &str, source_root: Option<&str>) -> std::path::PathBuf {
    if let Some(root) = source_root {
        std::path::Path::new(root).join(file_path)
    } else {
        std::path::PathBuf::from(file_path)
    }
}

/// Full pipeline: parse perf data and generate annotations for all files.
pub fn annotate_perf_data(
    perf_data_path: &Path,
    config: &PerfConfig,
) -> io::Result<Vec<FileAnnotation>> {
    let locations = parse_perf_data(perf_data_path)?;

    if locations.is_empty() {
        return Ok(Vec::new());
    }

    let total_samples: u64 = locations.iter().map(|l| l.samples).sum();
    let file_perfs = aggregate_by_file(&locations, config);

    let mut annotations = Vec::new();

    for (file_path, file_perf) in file_perfs {
        let source_path = resolve_source_path(&file_path, config.source_root.as_deref());

        if source_path.exists() {
            match annotate_file(&source_path, &file_perf, total_samples, config) {
                Ok(annotation) => annotations.push(annotation),
                Err(e) => eprintln!("Warning: Could not read {}: {}", file_path, e),
            }
        } else {
            eprintln!("Warning: Source file not found: {}", file_path);
        }
    }

    // Sort by total samples (hottest files first)
    annotations.sort_by(|a, b| b.total_samples.cmp(&a.total_samples));

    Ok(annotations)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_perf_report_output_basic() {
        let output = r#"
# To display the perf.data header info, please use --header/--header-only options.
#
# Samples: 318  of event 'cpu_core/cycles/P'
# Event count (approx.): 276899014
#
# Overhead  Samples  Source:Line
# ........  .......  ...........
#
    10.73%       33  /home/user/project/src/main.rs:7
     7.33%       23  /home/user/project/src/main.rs:6
     5.12%       16  /home/user/project/src/main.rs:22
     3.44%        4  ??:0
"#;

        let locations = parse_perf_report_output(output);

        assert_eq!(locations.len(), 3); // ??:0 should be skipped

        let mut loc_map: HashMap<(String, usize), u64> = HashMap::new();
        for loc in &locations {
            loc_map.insert((loc.file.clone(), loc.line), loc.samples);
        }

        assert_eq!(
            loc_map.get(&("/home/user/project/src/main.rs".to_string(), 7)),
            Some(&33)
        );
        assert_eq!(
            loc_map.get(&("/home/user/project/src/main.rs".to_string(), 6)),
            Some(&23)
        );
        assert_eq!(
            loc_map.get(&("/home/user/project/src/main.rs".to_string(), 22)),
            Some(&16)
        );
    }

    #[test]
    fn test_parse_perf_report_output_various_extensions() {
        let output = r#"
    10.00%       10  /path/to/file.c:10
    10.00%       10  /path/to/file.cpp:20
    10.00%       10  /path/to/file.go:30
    10.00%       10  /path/to/file.py:40
    10.00%       10  /path/to/file.js:50
    10.00%       10  /path/to/file.ts:60
"#;

        let locations = parse_perf_report_output(output);
        assert_eq!(locations.len(), 6);
    }

    #[test]
    fn test_parse_perf_report_output_empty() {
        let output = "";
        let locations = parse_perf_report_output(output);
        assert!(locations.is_empty());
    }

    #[test]
    fn test_parse_perf_report_output_no_matches() {
        let output = r#"
# some header
# more headers
   100.00%        4  ??:0
"#;

        let locations = parse_perf_report_output(output);
        assert!(locations.is_empty()); // ??:0 doesn't match valid source files
    }

    #[allow(deprecated)]
    #[test]
    fn test_parse_perf_script_output_basic() {
        let output = r#"
            7fff12345678 main+0x10 /home/user/project/src/main.rs:42
            7fff12345678 main+0x10 /home/user/project/src/main.rs:42
            7fff12345679 foo+0x20 /home/user/project/src/main.rs:100
            7fff1234567a bar+0x30 /home/user/project/src/lib.rs:50
        "#;

        let locations = parse_perf_script_output(output);

        assert_eq!(locations.len(), 3);

        let mut loc_map: HashMap<(String, usize), u64> = HashMap::new();
        for loc in &locations {
            loc_map.insert((loc.file.clone(), loc.line), loc.samples);
        }

        assert_eq!(
            loc_map.get(&("/home/user/project/src/main.rs".to_string(), 42)),
            Some(&2)
        );
        assert_eq!(
            loc_map.get(&("/home/user/project/src/main.rs".to_string(), 100)),
            Some(&1)
        );
        assert_eq!(
            loc_map.get(&("/home/user/project/src/lib.rs".to_string(), 50)),
            Some(&1)
        );
    }

    #[allow(deprecated)]
    #[test]
    fn test_parse_perf_script_output_various_extensions() {
        let output = r#"
            addr sym /path/to/file.c:10
            addr sym /path/to/file.cpp:20
            addr sym /path/to/file.go:30
            addr sym /path/to/file.py:40
            addr sym /path/to/file.js:50
            addr sym /path/to/file.ts:60
        "#;

        let locations = parse_perf_script_output(output);
        assert_eq!(locations.len(), 6);
    }

    #[allow(deprecated)]
    #[test]
    fn test_parse_perf_script_output_empty() {
        let output = "";
        let locations = parse_perf_script_output(output);
        assert!(locations.is_empty());
    }

    #[allow(deprecated)]
    #[test]
    fn test_parse_perf_script_output_no_matches() {
        let output = r#"
            some random text
            no source locations here
            7fff12345678 main+0x10 [unknown]
        "#;

        let locations = parse_perf_script_output(output);
        assert!(locations.is_empty());
    }

    #[test]
    fn test_samples_to_time_ns() {
        // At 1000 Hz, 1 sample = 1ms = 1,000,000 ns
        assert_eq!(samples_to_time_ns(1, 1000), 1_000_000);
        assert_eq!(samples_to_time_ns(1000, 1000), 1_000_000_000); // 1 second

        // At 4000 Hz (default), 1 sample = 0.25ms = 250,000 ns
        assert_eq!(samples_to_time_ns(1, 4000), 250_000);
        assert_eq!(samples_to_time_ns(4000, 4000), 1_000_000_000); // 1 second

        // Edge cases
        assert_eq!(samples_to_time_ns(0, 4000), 0);
        assert_eq!(samples_to_time_ns(100, 0), 0);
    }

    #[test]
    fn test_format_time_ns() {
        assert_eq!(format_time_ns(0), "");
        assert_eq!(format_time_ns(500), "500 ns");
        assert_eq!(format_time_ns(1_500), "1.50 µs");
        assert_eq!(format_time_ns(500_000), "500.00 µs");
        assert_eq!(format_time_ns(1_500_000), "1.50 ms");
        assert_eq!(format_time_ns(684_000_000), "684.00 ms");
        assert_eq!(format_time_ns(1_500_000_000), "1.50 s");
        assert_eq!(format_time_ns(15_250_000_000), "15.25 s");
        assert_eq!(format_time_ns(20_490_000_000), "20.49 s");
    }

    #[test]
    fn test_aggregate_by_file() {
        let locations = vec![
            SourceLocation {
                file: "src/main.rs".to_string(),
                line: 10,
                samples: 100,
            },
            SourceLocation {
                file: "src/main.rs".to_string(),
                line: 20,
                samples: 50,
            },
            SourceLocation {
                file: "src/lib.rs".to_string(),
                line: 30,
                samples: 50,
            },
        ];

        let config = PerfConfig {
            sample_freq_hz: 1000, // 1 sample = 1ms for easy calculation
            ..Default::default()
        };

        let file_perfs = aggregate_by_file(&locations, &config);

        assert_eq!(file_perfs.len(), 2);

        let main_perf = file_perfs.get("src/main.rs").unwrap();
        assert_eq!(main_perf.total_samples, 150);
        assert_eq!(main_perf.lines.len(), 2);

        let line_10 = main_perf.lines.get(&10).unwrap();
        assert_eq!(line_10.samples, 100);
        assert!((line_10.percentage - 50.0).abs() < 0.01); // 100/200 = 50%
        assert_eq!(line_10.time_ns, 100_000_000); // 100ms

        let lib_perf = file_perfs.get("src/lib.rs").unwrap();
        assert_eq!(lib_perf.total_samples, 50);
    }
}

