# jstyle

基于 Rust 和 `tree-sitter-java` 的 Java 格式化器与风格检查器，目标规则来自 `code-style.md`。Cargo package 名称仍为 `tomatos-java-style`，安装后的 CLI 命令为 `jstyle`。

## 当前命令

```bash
# 直接运行已编译的 CLI
cargo build --release
./target/release/jstyle format src/main/java

# 安装为全局命令
cargo install --path .
jstyle format src/main/java

# 读取当前目录向上最近的 jstyle.toml，并处理 source-dirs
cargo run -- format

# 原地格式化指定文件或目录
cargo run -- format src/main/java

# 从 stdin 读取并写到 stdout
cat Example.java | cargo run -- format -- -

# 检查格式和可静态判断的规则
cargo run -- check src/main/java

# JSON 诊断
cargo run -- check --message-format json src/main/java
```

`format` 对文件使用同目录临时文件和原子 rename 写回；文件或目录模式完成后会将处理摘要输出到 stderr，例如 `formatted 3, unchanged 1, skipped 1`。stdin 模式的 stdout 只输出格式化后的源码，不输出摘要。`check` 不写文件。批量格式化遇到单个文件失败时会跳过该文件并继续处理，最终返回非零退出码。使用 `--message-format json` 时，格式化摘要会以 JSON 行输出。

## 配置

在项目根目录或模块目录放置 `jstyle.toml`：

```toml
# Legacy single project package prefix.
project-package = "com.cloudmall"
# Multiple project package prefixes take precedence when configured.
project-packages = [
    "com.cloudmall.*",
    "com.custom.*",
    "com.myJavaTeam.*",
]
# Number of spaces per indentation level.
indent-size = 4
# Independent line width for formatted method Javadocs.
javadoc-line-width = 100
source-dirs = [
    "src/main/java",
    "src/test/java",
]
```

无路径执行时必须配置非空的 `source-dirs`。目录处理时，每个 Java 文件使用路径上最近的 `jstyle.toml`。

## 设计边界

- 输入和输出使用 UTF-8；输出统一为 LF，并保证一个文件末尾换行。
- 语法解析失败时不写回文件；错误诊断使用 1-based 行号和字符列号，不展示内部 UTF-8 byte 偏移。
- 注释、字符串、字符字面量和文本块的内容不改写。
- `code-style-agent.md` 中需要业务语义的重构规则不由 formatter 自动执行。
- `format` 会规范方法和构造器已有的 Javadoc 排版；`check` 会检查方法 Javadoc 契约，构造器和 `@Override` 方法不强制要求。
- 当前 `check` 实现了 Import、通用命名、Javadoc、行宽和跨行嵌套调用深度（最多 4 层）的源码级检查；业务语义需要 classpath 的规则会跳过。
- 注释违规和集合判空规则按需求暂不加入检查器。

## 验证

```bash
cargo fmt --all -- --check
cargo test
```

本环境若无法访问 crates.io，需要先准备 Cargo 缓存后再执行 `cargo check` 或 `cargo test`。
