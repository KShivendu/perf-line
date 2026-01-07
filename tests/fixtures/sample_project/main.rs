// A simple program with predictable hotspots for profiling
fn main() {
    let mut sum = 0u64;
    
    // Hot loop 1: simple computation
    for i in 0..10_000_000 {
        sum += expensive_add(i);
    }
    
    // Hot loop 2: string operations  
    let mut strings = Vec::new();
    for i in 0..100_000 {
        strings.push(format_number(i));
    }
    
    println!("Sum: {}, Strings: {}", sum, strings.len());
}

#[inline(never)]
fn expensive_add(x: u64) -> u64 {
    x.wrapping_mul(31).wrapping_add(17)
}

#[inline(never)]
fn format_number(n: u64) -> String {
    format!("number_{:08}", n)
}
