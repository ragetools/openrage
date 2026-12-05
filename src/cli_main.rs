use std::process::ExitCode;

#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    or_title::schema::init_meta_host(or_title::config::config_dir);
    or_cli::run(&args[1..])
}
