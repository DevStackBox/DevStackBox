#[cfg(debug_assertions)]
fn main() {
    use devstackbox_lib::mcp;
    let args: Vec<_> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--mcp-stdio") {
        std::process::exit(mcp::relay(args.get(2)));
    }
    let root = std::path::PathBuf::from(std::env::var_os("DEVSTACKBOX_DATA_DIR").unwrap());
    assert!(root.join("qualification.marker").is_file());
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let _enter = runtime.enter();
    for _ in 0..2 {
        println!("{}", mcp::qualification_invite().unwrap());
    }
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
}
#[cfg(not(debug_assertions))]
fn main() {
    panic!("Only available in disposable debug tests")
}
