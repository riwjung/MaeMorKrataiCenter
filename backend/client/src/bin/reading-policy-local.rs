#[cfg(not(target_arch = "wasm32"))]
#[path = "reading_policy_local/host.rs"]
mod host;

#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::process::ExitCode {
    host::main()
}

#[cfg(target_arch = "wasm32")]
fn main() {}
