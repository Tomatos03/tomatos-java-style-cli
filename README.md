# jstyle

基于 Rust 和 `tree-sitter-java` 的 Java 格式化器与风格检查器。所有格式与检查规则都用 Rust 实现并编译进 CLI 二进制（Cargo package 名为 `tomatos-java-style`，命令为 `jstyle`），**运行时不依赖任何外部规则文件**。

## 特性

**格式化（`jstyle format`）**
- 确定性且幂等：重复格式化结果不变；注释、字符串、字符字面量与文本块内容不改写。
- 链式调用点对齐：`Wrappers.<T>lambdaQuery()` 等泛型调用头的链点从内部首个 `.` 列统一推起；链调用参数展开时 `)` 与链点列对齐。
- `if`/`else if` 复合二元条件置于括号内断行，`)` 与语句对齐；单一运算（如 `matched == null`）永不拆行。
- 二元/三元表达式操作符前置断行；`for`/`while`/`do-while` 条件按需断行。
- 方法/调用参数列表按 `chain-argument-line-width` 展开；参数注解支持逐层堆叠（`@Param("userId")` 单独成行后再叠变量声明）。
- 方法 Javadoc 按内容宽度换行（CJK 与受保护 token 不拆），自动维护摘要段 `<p>` 标签。
- import 排序分组（JDK / 第三方 / 项目包）并移除未使用的 import（保守语法级启发式，不依赖 classpath）。
- 支持接口 `extends` 子句、接口常量文本块、注解数组与嵌套注解等构造。
- 无法打印的构造（如 record pattern 参数）报错跳过，绝不静默丢弃内容。

**检查（`jstyle check`）**
- 不写文件，按内置规则校验：import、命名、Javadoc 契约、行宽、跨行嵌套调用深度（最多 4 层）。
- 需要业务语义或 classpath 的规则不自动执行。

## 当前命令

```bash
# 直接运行已编译的 CLI
cargo build --release
./target/release/jstyle format src/main/java

# 安装为全局命令
cargo install --path .
install -Dm755 target/release/jstyle "$HOME/.local/bin/jstyle"   # 也常用 ~/.cargo/bin

# 读取当前目录向上最近的 jstyle.toml，并处理 source-dirs（可从项目任意子目录执行）
jstyle format

# 原地格式化指定文件或目录
jstyle format src/main/java

# 从 stdin 读取并写到 stdout
cat Example.java | jstyle format -- -

# 检查格式和可静态判断的规则
jstyle check src/main/java

# JSON 诊断
jstyle check --message-format json src/main/java

# 常用选项：--indent-size <n>、--project-package <pkg>、--jobs <n>、--message-format text|json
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
# Max content characters per line for formatted method Javadocs.
javadoc-content-width = 100
# 每行最大宽度（含缩进），布局引擎的硬约束。
line-width = 100
# 参数列表平排超过该宽度时强制展开；常规设为略小于 line-width。
chain-argument-line-width = 90
source-dirs = [
    "src/main/java",
    "src/test/java",
    "services/*/src/main/java",
]
```

- `source-dirs`：无路径执行时扫描的源码根目录（相对配置文件目录），支持 `*` 通配（匹配**单层**目录名，如 `services/*/src/main/java`）；缺省（未配置或为空数组）时自动发现配置目录下所有 `src/main/java`（跳过 `.git`、`target`、`build`、隐藏目录与符号链接）。字面目录不存在或通配展开结果为空时报错。
- `line-width`（默认 100）：每行最大宽度（含缩进），所有换行决策都以它为准。
- `chain-argument-line-width`（默认 80）：参数列表平排超过该宽度时强制展开，即使整行仍放得进 `line-width`。
- `javadoc-content-width`（默认 100，兼容旧名 `javadoc-line-width`）：方法 Javadoc 换行宽度。
- `project-package` / `project-packages`：项目包前缀，用于 import 分组与命名检查。

无路径执行时从当前目录向上查找最近的 `jstyle.toml`（可从项目任意子目录执行）；目录处理时，每个 Java 文件使用路径上最近的 `jstyle.toml`。

## 设计边界

- 输入和输出使用 UTF-8；输出统一为 LF，并保证一个文件末尾换行。
- 语法解析失败时不写回文件；错误诊断使用 1-based 行号和字符列号，不展示内部 UTF-8 byte 偏移。
- 注释、字符串、字符字面量和文本块的内容不改写。
- `format` 会移除未使用的 import：当某个 import 的简单名在整个文件中从未出现（代码标识符、注释和 Javadoc 中都没有）时删除该行。该判断是保守的语法级启发式，不依赖 classpath：同名标识符以任何形式出现过就保留，因此不会误删仍在使用的 import；同一简单名被多次 import 时全部保留，通配符 import 不处理。
- `format` 会规范方法和构造器已有的 Javadoc 排版；`check` 会检查方法 Javadoc 契约，构造器和 `@Override` 方法不强制要求。
- 注释违规和集合判空规则按需求暂不加入检查器。

## 验证

```bash
cargo fmt --all -- --check
cargo test
cargo clippy --all-targets
```

本环境若无法访问 crates.io，需要先准备 Cargo 缓存后再执行 `cargo check` 或 `cargo test`。
