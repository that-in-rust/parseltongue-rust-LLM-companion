use std::sync::Mutex;

pub fn run_job(slot: &Mutex<()>, valid: bool) -> &'static str {
    let Ok(_ticket) = slot.try_lock() else {
        return "busy";
    };
    if !valid {
        return "rejected";
    }
    "accepted"
}
