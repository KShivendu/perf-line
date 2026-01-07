use clap::{Parser, ValueEnum};
use perf_line::{annotate_perf_data, format_time_ns, FileAnnotation, PerfConfig};
use std::io;
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "perf-line")]
#[command(about = "Annotate source code with per-line perf profiling data", long_about = None)]
struct Cli {
    /// Path to perf.data file
    #[arg(short, long, default_value = "perf.data")]
    perf_data: PathBuf,

    /// Output format
    #[arg(short, long, value_enum, default_value = "terminal")]
    format: OutputFormat,

    /// Minimum percentage threshold to display
    #[arg(short, long, default_value = "0.0")]
    threshold: f64,

    /// Source root directory for resolving paths
    #[arg(short, long)]
    source_root: Option<PathBuf>,

    /// Sampling frequency in Hz (default: 4000, typical perf default)
    #[arg(long, default_value = "4000")]
    freq: u64,

    /// Filter to specific files (substring match on path)
    /// Can be specified multiple times: --filter main.rs --filter lib.rs
    #[arg(long, short = 'F')]
    filter: Vec<String>,

    /// List files with profiling data (don't show source)
    #[arg(long, short = 'l')]
    list: bool,
}

#[derive(Clone, ValueEnum, PartialEq)]
enum OutputFormat {
    Terminal,
    Json,
}

fn main() -> io::Result<()> {
    let cli = Cli::parse();

    let config = PerfConfig {
        sample_freq_hz: cli.freq,
        threshold_percent: cli.threshold,
        source_root: cli.source_root.map(|p| p.to_string_lossy().to_string()),
    };

    eprintln!("Parsing perf data from {:?}...", cli.perf_data);

    let annotations = annotate_perf_data(&cli.perf_data, &config)?;

    if annotations.is_empty() {
        eprintln!("No profiling data found. Make sure perf.data was recorded with debug symbols.");
        eprintln!("Try: perf record -g -F 4000 your_program");
        return Ok(());
    }

    // Apply file filters if specified
    let annotations: Vec<FileAnnotation> = if cli.filter.is_empty() {
        annotations
    } else {
        annotations
            .into_iter()
            .filter(|a| cli.filter.iter().any(|f| a.path.contains(f)))
            .collect()
    };

    let total_samples: u64 = annotations.iter().map(|a| a.total_samples).sum();
    eprintln!(
        "Found {} files with {} total samples",
        annotations.len(),
        total_samples
    );

    // List mode: just show files with their sample counts
    if cli.list {
        output_list(&annotations);
        return Ok(());
    }

    match cli.format {
        OutputFormat::Terminal => output_terminal(&annotations),
        OutputFormat::Json => output_json(&annotations)?,
    }

    Ok(())
}

fn output_list(annotations: &[FileAnnotation]) {
    println!("\n{:>8}  {:>10}  {}", "Samples", "Time", "File");
    println!("{}", "-".repeat(60));
    for file_ann in annotations {
        if file_ann.total_samples > 0 {
            println!(
                "{:>8}  {:>10}  {}",
                file_ann.total_samples,
                format_time_ns(file_ann.total_time_ns),
                file_ann.path
            );
        }
    }
}

fn output_terminal(annotations: &[FileAnnotation]) {
    for file_ann in annotations {
        if file_ann.lines.iter().all(|l| l.samples == 0) {
            continue;
        }

        println!("\n\x1b[1;36m=== {} ===\x1b[0m", file_ann.path);
        println!(
            "Total: {} samples ({})\n",
            file_ann.total_samples,
            format_time_ns(file_ann.total_time_ns)
        );

        for line in &file_ann.lines {
            let time_str = if line.samples > 0 {
                format!(
                    "{:>12} ({:>5.2}%)",
                    format_time_ns(line.time_ns),
                    line.percentage
                )
            } else {
                " ".repeat(21)
            };

            let color = get_heat_color(line.percentage);
            println!(
                "\x1b[2m{:>5}\x1b[0m │ {}{}\x1b[0m │ {}",
                line.line_num, color, time_str, line.content
            );
        }
    }
}

fn get_heat_color(percentage: f64) -> &'static str {
    if percentage > 10.0 {
        "\x1b[1;91m" // Bright red
    } else if percentage > 5.0 {
        "\x1b[1;31m" // Red
    } else if percentage > 1.0 {
        "\x1b[1;33m" // Yellow
    } else if percentage > 0.5 {
        "\x1b[1;94m" // Bright blue
    } else if percentage > 0.0 {
        "\x1b[34m" // Blue
    } else {
        "\x1b[2m" // Dim
    }
}

fn output_json(annotations: &[FileAnnotation]) -> io::Result<()> {
    let json = serde_json::to_string_pretty(annotations)
        .map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;
    println!("{}", json);
    Ok(())
}
