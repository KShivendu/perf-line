//! Integration tests using real perf script output fixtures

use perf_line::{
    aggregate_by_file, annotate_file, format_time_ns, parse_perf_script_output, PerfConfig,
};
use std::path::Path;

const FIXTURE_PERF_OUTPUT: &str = include_str!("fixtures/perf_script_output.txt");

#[test]
fn test_parse_real_perf_output() {
    let locations = parse_perf_script_output(FIXTURE_PERF_OUTPUT);

    // Should find samples from the profiled binary
    assert!(!locations.is_empty(), "Should parse some source locations");

    // Check we found main.rs samples
    let main_rs_samples: Vec<_> = locations
        .iter()
        .filter(|l| l.file.ends_with("main.rs"))
        .collect();

    assert!(
        !main_rs_samples.is_empty(),
        "Should find samples in main.rs"
    );

    // Verify sample counts make sense
    for loc in &locations {
        assert!(loc.samples > 0, "All locations should have positive samples");
        assert!(loc.line > 0, "All locations should have valid line numbers");
    }
}

#[test]
fn test_aggregate_real_data() {
    let locations = parse_perf_script_output(FIXTURE_PERF_OUTPUT);
    let config = PerfConfig::default();

    let file_perfs = aggregate_by_file(&locations, &config);

    // Should have aggregated data
    assert!(!file_perfs.is_empty());

    // Check total samples add up
    let total_from_locations: u64 = locations.iter().map(|l| l.samples).sum();
    let total_from_files: u64 = file_perfs.values().map(|f| f.total_samples).sum();

    assert_eq!(
        total_from_locations, total_from_files,
        "Total samples should match"
    );

    // Verify percentages sum to ~100%
    let total_percentage: f64 = file_perfs
        .values()
        .flat_map(|f| f.lines.values())
        .map(|l| l.percentage)
        .sum();

    assert!(
        (total_percentage - 100.0).abs() < 0.1,
        "Percentages should sum to 100%"
    );
}

#[test]
fn test_annotate_real_source_file() {
    let locations = parse_perf_script_output(FIXTURE_PERF_OUTPUT);
    let config = PerfConfig::default();

    let file_perfs = aggregate_by_file(&locations, &config);
    let total_samples: u64 = locations.iter().map(|l| l.samples).sum();

    // Find main.rs in the perf data
    let main_rs_perf = file_perfs
        .iter()
        .find(|(path, _)| path.ends_with("main.rs"));

    if let Some((_, file_perf)) = main_rs_perf {
        // Try to annotate the actual source file
        let source_path = Path::new("tests/fixtures/sample_project/main.rs");

        if source_path.exists() {
            let annotation =
                annotate_file(source_path, file_perf, total_samples, &config).unwrap();

            // Should have annotations for all source lines
            assert!(!annotation.lines.is_empty());

            // Hot lines should have non-zero time
            let hot_lines: Vec<_> = annotation.lines.iter().filter(|l| l.samples > 0).collect();

            assert!(!hot_lines.is_empty(), "Should have some hot lines");

            // Verify time formatting works for hot lines
            for line in &hot_lines {
                let time_str = format_time_ns(line.time_ns);
                assert!(!time_str.is_empty(), "Hot lines should have formatted time");
            }
        }
    }
}

#[test]
fn test_time_calculation_consistency() {
    let locations = parse_perf_script_output(FIXTURE_PERF_OUTPUT);

    // Test with different frequencies
    for freq in [1000, 4000, 10000] {
        let config = PerfConfig {
            sample_freq_hz: freq,
            ..Default::default()
        };

        let file_perfs = aggregate_by_file(&locations, &config);

        for file_perf in file_perfs.values() {
            // Total time should equal sum of line times
            let sum_line_times: u64 = file_perf.lines.values().map(|l| l.time_ns).sum();
            assert_eq!(
                file_perf.total_time_ns, sum_line_times,
                "Total time should match sum of line times"
            );
        }
    }
}

#[test]
fn test_hot_lines_identification() {
    let locations = parse_perf_script_output(FIXTURE_PERF_OUTPUT);
    let config = PerfConfig::default();

    let file_perfs = aggregate_by_file(&locations, &config);

    // Collect all lines and sort by samples
    let mut all_lines: Vec<_> = file_perfs
        .values()
        .flat_map(|f| f.lines.values())
        .collect();

    all_lines.sort_by(|a, b| b.samples.cmp(&a.samples));

    // Top lines should have significant percentage
    if let Some(hottest) = all_lines.first() {
        assert!(
            hottest.percentage > 0.0,
            "Hottest line should have non-zero percentage"
        );
        println!(
            "Hottest line: {}% ({} samples, {})",
            hottest.percentage,
            hottest.samples,
            format_time_ns(hottest.time_ns)
        );
    }
}

