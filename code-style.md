---
description: Java代码风格约束(工具可机械执行部分:命名、Import、格式、Javadoc、注释)。需语义理解、仅 agent/LLM 可执行的规则见 code-style-agent.md。
paths: "**/*.java"
---

## 命名

| 元素 | 约定 | 示例 |
|------|------|------|
| 类/接口 | PascalCase | `UserService` |
| 业务枚举（DB 字段有限值集合） | `*Enum`（以 Enum 后缀结尾） | `StatusEnum`、`LimitEnum` |
| 方法/变量 | camelCase | `getUserById` |
| 类级常量（`static final`） | UPPER_SNAKE_CASE | `MAX_RETRY` |
| 方法体局部变量（含 `final` / 非 `final`） | camelCase | `skuIdInSql` |
| Service 接口 | `I*Service` | `IAuthService` |
| Service 实现 | `*Service`（去 I） | `AuthService` |
| 分页查询方法 | `page*` | `pageUserInfos` |

## Import

顺序：普通导入按 JDK → 第三方（字母序）→ 项目内（字母序）排列，静态导入整体位于普通导入之后，并在静态导入内部重复同样的分组顺序。组间空行分隔；多个项目包前缀各自独立成组。禁止 `import *`。每组内部按字母序；禁止 `import static *`。
分组口径：JDK 组 = `java.*` / `javax.*`；第三方组 = 其余非项目包（`cn.hutool.*` / `com.baomidou.*` / `jakarta.*` / `lombok.*` / `org.*` 等，按字母序）；项目组 = `jstyle.toml` 中配置的 `project-packages` 前缀。

## 格式

- 默认 4 空格缩进，可通过 `jstyle.toml` 的 `indent-size` 配置；K&R 大括号风格（左大括号不换行，`else` / `catch` / `finally` 与右大括号同行）
- 空方法/构造器实现体（无内容，注释不算内容）折叠为单行 `{}`；仅含单行块注释（含 `/** ... */`）时折叠为 `{ /* ... */ }`；含行注释或多行注释时保持多行，避免行注释吞掉闭合括号。
- 每行不得超过 100 字符（含缩进）。超长时必须按本章（`链式调用` / `方法调用跨行` / `方法声明换行`）规则换行拆分；链式对齐风格中首行之后的调用行不因超限切换为独立风格，确实无法拆分时允许超限，并应通过抽取局部变量消除
- 注解必须各自独占一行；同一组注解按注解文本长度升序排列，长度相同时按字典序排列。

### 链式调用

链式调用由若干**调用**（call）串联组成，每个 `.method()` 是一次调用，计量用「调用数」。

- 调用数 ≤ 2：方法调用书写在同一行。例外（需展开为多行）：任一调用的参数跨行展开，或整行超过 100 字符——按对齐风格展开；
- 调用数 > 2：必须展开成多行。展开风格按条件强制选用（见下）；
- 接收者本身已超过 100 字符时，`.成员` 保持与接收者同行（不拆行），整行允许超限——拆行无收益，且 `类型名.常量` 属于同一逻辑整体；接收者未超宽、加上 `.成员` 才超宽时，正常拆行；

**对齐风格**：每个调用单独占用一行，`.` 与链首调用的点对齐。首调用可与接收者同行。链首调用没有 `.` 时，对齐基准由作者按可读性选择。复合嵌套参数不改变外层链的风格选择，内部按 `方法调用跨行` 规则排版；后续调用行超 100 字符时不切换为每次调用独立。

```java
return Normalizer.normalize(text.trim(), Normalizer.Form.NFKC)
                 .replaceAll("\\s+", " ")
                 .toLowerCase();
```

**每次调用独立风格**（首行超过 100 字符时强制使用）：接收者表达式独占一行，链调用从下一行开始；顶层链调用列固定为语句起始列 +8，`.` 不要求对齐。嵌套链在所属外层调用列基础上再增加 8 空格。

「含嵌套」仅用于确定嵌套参数的递归排版，不改变外层对齐/独立风格的选择。复合参数包括：lambda 体（指 lambda 体为多语句或复合结构） / 调用数 > 1 的链。lambda 体为单个方法或构造调用、单调用嵌套（如 `text.trim()`、`() -> new IllegalArgumentException(...)`）不算复合嵌套。

调用数 ≤ 2 的链一律同行或按对齐风格展开（即使含嵌套也不触发每次调用独立）；调用数 > 2 的链按 100 字符阈值选用对齐或独立风格。

每次调用独立风格规则：

- 接收者表达式独占一行（前可带 `=` / `(` / `->` 等前缀），顶层链调用从下一行开始，列位置为语句起始列 +8；嵌套链在所属外层调用列基础上再增加 8 空格；
- 嵌套链（lambda 体 / 参数内）递归应用本规则；
- 链调用内单个调用因参数过长需跨行时，参数按 `方法调用跨行` 展开。

```java
return xxxMapper
        .selectList(
                Wrappers.<ProductDO>lambdaQuery()
                        .eq(ProductDO::getStatus, StatusEnum.ENABLED)
        )
        .stream()
        .toList();
```

### 方法调用跨行

方法/构造器调用跨行书写（`(` 与 `)` 不在同一行）时：

1. `(` 后换行，第一个参数不写在 `(` 同行。例外：参数为表达式 lambda 或嵌套调用（方法/构造器调用）时，首参可与 `(` 同行；lambda 体为链时按 `链式调用` 嵌套规则展开；
2. 参数排版：能同行放下可同行；参数过多或单行超过 100 字符时每个参数单独占一行。参数缩进 = 语句起始列（单调用）或链调用列（链式）的 +8 列。「语句起始列」指整条语句第一个 token 的列（含 `return`、`List<X> x =` 等）；「链调用列」指链首调用 `.` 的列；
3. 收尾 `)` 不与参数同行。嵌套调用收尾按「聚合与否」与「对齐基准」两条独立规则：
   - 聚合与否：聚合 `))` / `));` 仅允许出现在最外层调用与其**直接嵌套子调用**之间。「直接嵌套子调用」指语法上直接作为最外层调用参数的单个方法/构造器调用；表达式 lambda 体中的单个方法/构造器调用视为直接子调用，更深层调用不算。聚合要求最外层首参同行；直接子调用自身首参换行与否不影响聚合；非直接子调用、或最外层首参换行时，闭合括号逐层各占一行，各自对齐自己的调用起始；
   - 对齐基准：链式调用（顶层表达式调用数 ≥ 2）对齐链调用列；一次方法调用（顶层仅 1 个调用，参数可嵌套）对齐语句起始（即规则 2 定义的「语句起始列」）。

嵌套调用作首参时，同行 / 换行两种形态均合法，由作者按可读性决定，评审不强制。
4. 跨行嵌套层数不超过 4 层。层数只统计「参数跨行展开」的方法 / 构造器调用：最外层 = 1，每层嵌套调用 +1；单行调用不计，链式调用整体不额外计层。超过 4 层时必须引入局部变量拆分（如抽取 collector / 中间结果）。

```java
// 禁止：收尾 `)` 贴着最后一个参数
Page<UserCouponResp> page = userCouponService.pageMine(
        UserContextHolder.getUserId(), status, current, size);

// 必须（首参换行）：收尾 `)` 单独占一行，与调用起始对齐
Page<UserCouponResp> page = userCouponService.pageMine(
        UserContextHolder.getUserId(), status, current, size
);

// 必须（首参同行 = 嵌套调用，链式）：收尾聚合 `));`，对齐链调用列
return specs.stream()
            .collect(Collectors.groupingBy(
                    ProductSkuSpecDO::getSkuId,
                    Collectors.mapping(ProductSkuSpecDO::getSpecValueId, Collectors.toList())
            ));

// 必须（首参同行 = 嵌套调用，单调用）：收尾聚合 `));`，对齐语句起始
return page.convert(product -> productConverter.toCompositeResp(
        product,
        finalBrandMap,
        finalImageMap,
        lowestPriceMap
));

// 必须（首参换行 = 嵌套调用）：收尾逐层各占一行
return buildSkuName(
        productService.assembleName(
                productId,
                specValues
        )
);

// 必须：参数过多/超长时每个参数单独占一行
AssertUtils.isTrue(
        values.add(normalize(value.getValue())),
        BizErrorCode.SPEC_VALUE_INVALID
);
```

豁免（维持惯用写法，不适用上述规则）：

- 控制语句与捕获头（`if` / `for` / `while` / `switch` / `catch`）：`){` 不拆行；`try` 使用 `try {` 形态，左大括号不换行。
- 块 lambda / 匿名类作为参数的调用：维持 `method(args, () -> { ... });` 形态，收尾 `});` 同行。
- 方法声明：由 `方法声明换行` 规则覆盖。

### 方法声明换行

当方法声明（修饰符 + 返回值 + 方法名 + 参数列表 + 左大括号）超过 100 字符时：

1. 每个参数单独占一行，固定缩进 8 个空格，不随方法所在的类或内部类缩进层级增加；
2. 右括号 `)` 单独占一行，左大括号 `{` 紧跟右括号后不换行。

```java
public Long createResource(
        String type,
        String code,
        String name,
        Long parentId,
        Integer sort,
        boolean enabled
) {
    // ...
}
```

### 二元表达式换行

覆盖全部二元操作符：逻辑/位 `&&` `||` `&` `|` `^`；比较/相等/移位 `==` `!=` `<` `>` `<=` `>=` `instanceof` `<<` `>>` `>>>`；算术 `+` `-` `*` `/` `%`。

- 仅整行超过 100 字符时换行，未超宽一律同行；
- 断行时操作符前置：操作符位于新行行首（`&& cond` / `|| cond`），赋值操作符（`=` 等）与三元表达式不适用；
- 续行缩进 = 该二元表达式起始列 + 8，**平铺**：所有续行同一缩进，不随嵌套深度增加；显式括号内（`a && (b || ...)`）的二元表达式同样平铺到最外层表达式起始列 + 8；
- 断点优先选顶层（最低优先级）操作符：`a && b || c && ...` 先断 `||`，仍超宽再在操作数内部断 `&&`；同一操作符的左结合长链按行宽均匀断行，续行可含多个操作数；
- 操作数内部的链式调用 / 方法参数跨行仍走各自规则；能在操作符处断开时优先断开，避免操作数被无谓拆开（如 `req.getAmount().compareTo(ZERO) > 0` 保持单行）；
- 操作符换行后 `.成员` 仍保持与接收者同行（`长枚举.常量` 不拆，整行允许超限）。

```java
AssertUtils.isTrue(
        req.getDiscountAmount() != null
                && req.getDiscountAmount().compareTo(BigDecimal.ZERO) > 0
                && req.getDiscountAmount().compareTo(threshold) < 0,
        BizErrorCode.COUPON_RULE_INVALID
);
```

## Javadoc

`jstyle check` 要求静态、普通、抽象方法有标准多行 Javadoc；构造器和带 `@Override` 注解的方法不强制检查。只要方法或构造器已有 Javadoc，`jstyle format` 都会自动规范其排版。Javadoc 必须位于方法注解之前，摘要与第一个 `@xxx` 标签之间保留一个空行：

```java
/**
 * 查询用户。
 *
 * @param userId 用户 ID
 * @return 用户信息
 * @throws BizException 用户不存在
 */
@Transactional
public User findUser(Long userId) {
}
```

`jstyle format` 会自动规范方法和构造器 Javadoc 的缩进、`*` 前缀、空行和换行；行宽由 `javadoc-line-width` 配置。`jstyle check` 校验 Javadoc 契约：

- `@param`：方法参数和泛型类型参数必须逐一匹配，描述不能为空；
- `@return`：非 `void` 方法必须有且只能有一个，描述不能为空；`void` 方法禁止使用；
- `@throws`：仅校验方法签名显式声明的异常，允许使用异常简单名，描述不能为空；
- 标签不要求固定顺序，其他 Javadoc 标签允许存在但不做语义校验；
- 单个方法的问题合并为一条 `javadoc.contract` 诊断。
