fn main() { alert(); }

fn alert() {
    #[cfg(feature = "live")]
    page();
    #[cfg(not(feature = "live"))]
    log_only();
}

fn page() { println!("PAGE"); }
fn log_only() { println!("LOG ONLY"); }
