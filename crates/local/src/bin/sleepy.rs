use std::time::Duration;

fn main() {
    let seconds: u64 = std::env::args()
        .nth(1)
        .and_then(|value| value.parse().ok())
        .unwrap_or(30);
    println!("sleepy: starting for {seconds}s");
    std::thread::sleep(Duration::from_secs(seconds));
    println!("sleepy: done");
}
