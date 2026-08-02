use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

fn temporary_directory() -> PathBuf {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock is after Unix epoch")
        .as_nanos();
    let path = std::env::temp_dir().join(format!("jstyle-cli-{nonce}"));
    fs::create_dir(&path).expect("create temporary directory");
    path
}

#[test]
fn reports_format_summary_and_skips_invalid_files() {
    let directory = temporary_directory();
    let good = directory.join("Good.java");
    let broken = directory.join("Broken.java");
    fs::write(&good, "class Good{void f(){if(true){return;}}}\n").expect("write good source");
    fs::write(&broken, "class Broken {\n    int value = ;\n}\n").expect("write broken source");

    let output = Command::new(env!("CARGO_BIN_EXE_jstyle"))
        .args(["format", directory.to_str().expect("UTF-8 path")])
        .output()
        .expect("run jstyle");

    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).expect("UTF-8 diagnostics");
    assert!(stderr.contains("formatted 1, unchanged 0, skipped 1"));
    assert!(stderr.contains("Broken.java:2:"));
    assert!(stderr.contains("Java source contains syntax errors"));
    assert!(!stderr.contains("near byte"));
    assert!(
        String::from_utf8(fs::read(&good).expect("read good source"))
            .expect("UTF-8 source")
            .contains("    void f()")
    );
    assert_eq!(
        fs::read_to_string(&broken).expect("read broken source"),
        "class Broken {\n    int value = ;\n}\n"
    );

    fs::remove_dir_all(directory).expect("remove temporary directory");
}

#[test]
fn emits_json_format_summary() {
    let directory = temporary_directory();
    let source = directory.join("Good.java");
    fs::write(&source, "class Good{}\n").expect("write source");

    let output = Command::new(env!("CARGO_BIN_EXE_jstyle"))
        .args([
            "format",
            "--message-format",
            "json",
            directory.to_str().expect("UTF-8 path"),
        ])
        .output()
        .expect("run jstyle");

    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).expect("UTF-8 summary"),
        "{\"mode\":\"format\",\"total\":1,\"formatted\":1,\"unchanged\":0,\"skipped\":0}\n"
    );

    fs::remove_dir_all(directory).expect("remove temporary directory");
}
