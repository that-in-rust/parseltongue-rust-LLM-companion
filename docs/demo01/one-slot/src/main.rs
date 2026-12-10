mod worker;
use std::sync::Mutex;

fn main() {
    let slot = Mutex::new(());
    println!("First job: {}", worker::run_job(&slot, false));
    println!("Next job:  {}", worker::run_job(&slot, true));
}
