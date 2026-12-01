use std::io;
use std::process::ExitCode;

fn main() -> ExitCode {
    let arguments = std::env::args_os().skip(1).collect::<Vec<_>>();
    let mut stdout = io::stdout().lock();
    let mut stderr = io::stderr().lock();
    parseltongue_graph_query_commands::run_query_command_line(&arguments, &mut stdout, &mut stderr)
}
