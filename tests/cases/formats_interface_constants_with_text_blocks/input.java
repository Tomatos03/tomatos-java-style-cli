public interface ChatTemplates {

    /**
     * 润色 — 优化语法和表达，保持原意不变
     */
    String POLISH = """
            请润色以下文本，优化语法和表达：
            ```
            {userInput}
            ```
            保持原意不变，仅优化语言表达。
            """;

    String SIMPLE = "abc";
}
