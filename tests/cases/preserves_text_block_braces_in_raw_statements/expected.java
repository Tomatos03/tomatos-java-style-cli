class A {
    void m() {
        String sql = """
        SELECT {col} FROM t WHERE id = 1
        """;  // 注释
        Runnable r = () -> {
            go();
        };  // 注释
    }
}
