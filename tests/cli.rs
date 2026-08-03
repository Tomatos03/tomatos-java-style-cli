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

#[test]
fn reports_unsupported_argument_construct_without_dropping_content() {
    let directory = temporary_directory();
    let source = directory.join("RecordPattern.java");
    let original = "class A { void m(Object x) { foo(x instanceof Point(int a)); } }\n";
    fs::write(&source, original).expect("write source");

    let output = Command::new(env!("CARGO_BIN_EXE_jstyle"))
        .args(["format", directory.to_str().expect("UTF-8 path")])
        .output()
        .expect("run jstyle");

    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8(output.stderr).expect("UTF-8 diagnostics");
    assert!(
        stderr.contains("does not support: record_pattern"),
        "{stderr}"
    );
    // 参数中存在无法打印的构造时必须跳过并报错，绝不能静默替换为 `()` 导致内容丢失。
    assert_eq!(
        fs::read_to_string(&source).expect("read source"),
        original,
        "source must not be corrupted when an argument cannot be printed"
    );

    fs::remove_dir_all(directory).expect("remove temporary directory");
}

#[test]
fn discovers_sources_with_wildcard_source_dirs() {
    let directory = temporary_directory();
    let config = directory.join("jstyle.toml");
    fs::write(
        &config,
        "line-width = 100\nindent-size = 4\nchain-argument-line-width = 90\n\
         source-dirs = [\n    \"common/src/main/java\",\n    \"services/*/src/main/java\",\n]\n",
    )
    .expect("write config");
    for (module, class) in [
        ("services/a-service/src/main/java", "class A{}"),
        ("services/b-service/src/main/java", "class B{}"),
        ("common/src/main/java", "class C{}"),
        ("services/not-java", "class D{}"),
    ] {
        let path = directory.join(module);
        fs::create_dir_all(&path).expect("create module dir");
        fs::write(path.join(format!("{}.java", &class[6..7])), class).expect("write source");
    }

    let output = Command::new(env!("CARGO_BIN_EXE_jstyle"))
        .args(["format"])
        .current_dir(&directory)
        .output()
        .expect("run jstyle");

    assert_eq!(output.status.code(), Some(0), "{:?}", output);
    let stderr = String::from_utf8(output.stderr).expect("UTF-8 diagnostics");
    assert!(
        stderr.contains("formatted 3, unchanged 0, skipped 0"),
        "{stderr}"
    );

    fs::remove_dir_all(directory).expect("remove temporary directory");
}

#[test]
fn auto_discovers_java_source_roots_without_source_dirs() {
    let directory = temporary_directory();
    fs::write(
        directory.join("jstyle.toml"),
        "line-width = 100\nindent-size = 4\nchain-argument-line-width = 90\n",
    )
    .expect("write config");
    for (module, class) in [
        ("services/a-service/src/main/java", "class A{}"),
        ("services/b-service/src/main/java", "class B{}"),
    ] {
        let path = directory.join(module);
        fs::create_dir_all(&path).expect("create module dir");
        fs::write(path.join(format!("{}.java", &class[6..7])), class).expect("write source");
    }
    // 构建产物与隐藏目录必须被自动发现排除。
    let generated = directory.join("target/generated-sources/Gen.java");
    fs::create_dir_all(generated.parent().expect("generated parent")).expect("create target dir");
    fs::write(&generated, "class Gen{}\n").expect("write generated source");

    let output = Command::new(env!("CARGO_BIN_EXE_jstyle"))
        .args(["format"])
        .current_dir(&directory)
        .output()
        .expect("run jstyle");

    assert_eq!(output.status.code(), Some(0), "{:?}", output);
    let stderr = String::from_utf8(output.stderr).expect("UTF-8 diagnostics");
    assert!(
        stderr.contains("formatted 2, unchanged 0, skipped 0"),
        "{stderr}"
    );
    assert!(
        fs::read_to_string(&generated).expect("read generated source") == "class Gen{}\n",
        "target 目录下的文件不得被自动发现收录"
    );

    fs::remove_dir_all(directory).expect("remove temporary directory");
}

#[test]
fn errors_when_wildcard_source_dir_matches_nothing() {
    let directory = temporary_directory();
    fs::write(
        directory.join("jstyle.toml"),
        "line-width = 100\nindent-size = 4\nchain-argument-line-width = 90\n\
         source-dirs = [\n    \"services/*/missing\",\n]\n",
    )
    .expect("write config");
    fs::create_dir_all(directory.join("services/a-service")).expect("create module dir");

    let output = Command::new(env!("CARGO_BIN_EXE_jstyle"))
        .args(["format"])
        .current_dir(&directory)
        .output()
        .expect("run jstyle");

    assert_eq!(output.status.code(), Some(2), "{:?}", output);
    let stderr = String::from_utf8(output.stderr).expect("UTF-8 diagnostics");
    assert!(
        stderr.contains("source directory does not exist") && stderr.contains("services/*/missing"),
        "{stderr}"
    );

    fs::remove_dir_all(directory).expect("remove temporary directory");
}

#[test]
fn finds_root_config_and_auto_discovers_from_subdirectory() {
    let directory = temporary_directory();
    fs::write(
        directory.join("jstyle.toml"),
        "line-width = 100\nindent-size = 4\nchain-argument-line-width = 90\n",
    )
    .expect("write config");
    let module = directory.join("services/a-service");
    let source = module.join("src/main/java/com/a/A.java");
    fs::create_dir_all(source.parent().expect("source parent")).expect("create source dir");
    fs::write(&source, "class A{}\n").expect("write source");

    let output = Command::new(env!("CARGO_BIN_EXE_jstyle"))
        .args(["format"])
        .current_dir(&module)
        .output()
        .expect("run jstyle");

    assert_eq!(output.status.code(), Some(0), "{:?}", output);
    let stderr = String::from_utf8(output.stderr).expect("UTF-8 diagnostics");
    assert!(
        stderr.contains("formatted 1, unchanged 0, skipped 0"),
        "{stderr}"
    );

    fs::remove_dir_all(directory).expect("remove temporary directory");
}
